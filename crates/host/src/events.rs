use super::*;
use island::Control;
use launcher::Hit;
use menu::Action;
use native::*;
use search::Kind;
/// Steps of lights this near each other, in seconds, are drawn as one.
const TOGETHER: f64 = 0.012;
/// Messages that took this long to handle, in seconds, had a loop of
/// Windows' own among them, or may as well have.
const MODAL: f64 = 0.1;

/// Passes of the loop that failed one after another.
#[derive(Default)]
struct Trouble(u32);
impl Trouble {
    /// One more, after the loop ran for `lasted` seconds. How long to rest
    /// before the next, or nothing when it is time to give up: Sable that
    /// shows nothing for half a minute had better close, and give Windows
    /// its taskbar back. While nobody can see the desktop it only waits.
    fn met(&mut self, lasted: f64, unseen: bool) -> Option<f64> {
        if lasted > 10. {
            self.0 = 0
        }
        if !unseen || self.0 < 10 {
            self.0 += 1
        }
        (self.0 <= 30).then(|| (self.0 as f64 * 0.1).min(1.))
    }
}
/// One of the Hub's favourites as a Notch draws it. `state` says how a
/// control stands, and `pin` gives the name and the icon of a Dock item.
pub fn hub_tile(
    item: &HubItem,
    state: impl Fn(ControlId) -> Option<String>,
    pin: impl Fn(&str) -> (Option<String>, island::HubIcon),
) -> island::HubTile {
    use island::{HubIcon, HubTile};
    match item {
        HubItem::Action(action) => HubTile::tool(*action),
        HubItem::Pin(id) => {
            let (name, icon) = pin(id);
            HubTile {
                label: name.unwrap_or_else(|| "Unavailable".into()),
                icon,
                on: None,
            }
        }
        HubItem::Control(id) => HubTile {
            label: id.label().into(),
            icon: HubIcon::Glyph(menu::control_glyph(*id)),
            on: match state(*id).as_deref() {
                Some("On") => Some(true),
                Some("Off") => Some(false),
                _ => None,
            },
        },
        HubItem::Timer(minutes) => HubTile {
            label: if minutes % 60 == 0 {
                format!("{} h timer", minutes / 60)
            } else {
                format!("{minutes} min")
            },
            icon: HubIcon::Glyph(Glyph::Timer),
            on: None,
        },
    }
}
impl App {
    fn hold_answer(&mut self) {
        if self.reply_until.is_some() {
            self.reply_until = Some(now() + self.bar.prefs.reply_seconds as f64);
        }
    }
    fn preview_scroll(&mut self, s: usize, delta: f32, raw: bool, time: u32) {
        if self
            .preview_wheel
            .is_some_and(|(t, r, d)| r != raw && delta == d && time.abs_diff(t) <= 10)
        {
            self.preview_wheel = None;
            return;
        }
        self.preview_wheel = Some((time, raw, delta));
        let island = self.screens[s].island_mut();
        if let Some(a) = &mut island.agents.approval {
            if !a.wheel(delta) {
                return;
            }
        } else if island.state == State::Steps {
            island.scroll_steps(delta)
        } else {
            island.scroll_preview(delta)
        }
        self.screens[s].notch_surface_mut().dirty = true;
        self.hold_answer();
    }
    /// Set the state of the Notch the handlers speak of. One Notch at a
    /// time listens or stands open: the others go back to rest, and keep a
    /// glance if that is what they show.
    pub fn island_state(&mut self, state: State) {
        self.hover_open = None;
        self.hover_panel = None;
        let at = self.notch_at;
        if matches!(state, State::Active | State::Expanded | State::Steps) {
            for (s, screen) in self.screens.iter_mut().enumerate() {
                if let Some((surface, island)) = screen.notch.as_mut().filter(|_| s != at) {
                    if matches!(island.state, State::Active | State::Expanded) {
                        island.hover.target = None;
                        island.pressed = None;
                        island.agents.approval = None;
                        island.state = State::Rest;
                        surface.dirty = true
                    }
                }
            }
        }
        let island = self.island_mut();
        island.hover.target = None;
        if state == State::Active && (island.recording || island.recording_saving) {
            // Voice takes the head, including on a display that was only
            // showing the recorder's elapsed time.
            island.pressed = None;
            island.recording = false;
            island.recording_saving = false;
        }
        if state == State::Expanded && island.state != State::Expanded {
            island.alternate_hub = false;
        }
        if state != State::Expanded {
            island.agents.approval = None;
            // The power choices never wait behind a closed panel.
            island.tray.power = false;
            island.tray.armed = None;
        }
        island.state = state;
        self.screens[at].notch_surface_mut().dirty = true;
        // Behind a full-screen app the Notch comes out to act, and steps
        // back when it rests again.
        for s in self.all_notches() {
            let _ = self.reveal(s);
        }
        if state == State::Expanded {
            if self.island().tab == 4 {
                self.refresh_tray();
            }
            self.open_hub_widgets();
            // A Shelf that has just come into view wants its pictures.
            self.shelf_thumbs()
        } else if !self.bar.shelf.cells.is_empty() {
            // And one that has closed gives them up when the shell is idle.
            self.trim_at = Some(now() + 3.)
        }
    }
    /// Speak of the Notch on the display whose Dock was just used, where
    /// that display has one.
    pub fn aim_notch(&mut self) {
        let s = self.dock_at;
        if self.screens[s].notch.is_some()
            && self.screens[s].connected
            && self.screens[s].notch_wanted
        {
            self.notch_at = s
        }
    }
    pub fn open_hub(&mut self) {
        self.aim_notch();
        self.open_default_tab()
    }
    pub fn open_default_tab(&mut self) {
        let tab = self
            .bar
            .prefs
            .default_expanded_tab
            .resolve(self.island().tab);
        self.island_mut().tab = if self.island().agent_ear().is_some() {
            3
        } else {
            tab
        };
        self.island_state(State::Expanded)
    }
    fn hover_tick(&mut self, t: f64) {
        if let Some((s, Some(due))) = self.hover_panel {
            if t >= due {
                self.hover_panel = None;
                if self
                    .screens
                    .get(s)
                    .and_then(|m| m.notch.as_ref())
                    .is_some_and(|(_, n)| {
                        n.state == State::Expanded && n.pressed.is_none() && !n.dropping
                    })
                {
                    self.notch_at = s;
                    self.island_state(State::Rest);
                }
            }
        }
        let Some((s, deadline)) = self.hover_open else {
            return;
        };
        if t < deadline {
            return;
        }
        self.hover_open = None;
        if self.listener().is_some()
            || self.visible
            || self.bar.prefs.notch_trigger == NotchTrigger::ClickOnly
        {
            return;
        }
        if self
            .screens
            .get(s)
            .and_then(|screen| screen.notch.as_ref())
            .is_some_and(|(surface, n)| {
                surface.shown
                    && n.state == State::Rest
                    && !n.dropping
                    && n.pressed.is_none()
                    && (n.hover.target == Some(Control::Expand)
                        || (n.hover.target.is_none() && self.screens[s].edges.at_top))
            })
        {
            self.notch_at = s;
            self.open_default_tab();
            self.hover_panel = Some((s, None));
        }
    }
    pub fn voice(&mut self, m: avatar::Mood) {
        self.voice_start = now();
        self.meter = None;
        let island = self.island_mut();
        island.mood = m;
        island.elapsed = 0.;
        self.island_state(State::Active)
    }
    pub fn sync_taskbar(&mut self) {
        if !self.bar.writable {
            return;
        }
        let prior_count = self.bar.inventory.apps.len();
        self.bar.pins.sync_taskbar(&mut self.bar.inventory.apps);
        self.bar.inventory.correlated_windows = discovery::running(&mut self.bar.inventory.apps);
        self.pin_changed();
        // A shortcut found only in TaskBar also needs a live Search row.
        if prior_count != self.bar.inventory.apps.len() {
            self.scan()
        }
    }
    pub fn pin_changed(&mut self) {
        self.ui.assets = true;
        self.ui.dirty = true;
        self.bar.persist();
        self.bar.queue_icons();
        self.sync_items();
        self.sync_icons(false);
        // A Dock item among the Hub's favourites may have come or gone.
        self.sync_hub();
    }
    /// Put an app or a folder of the catalog on the Dock at `at`.
    pub fn pin_app(&mut self, id: &str, at: usize) -> bool {
        let app = self.bar.inventory.apps.iter().find(|a| a.id == id);
        let folder = app.is_some_and(|a| a.source == "Folder");
        let path = app
            // A program found only by its open window is kept by its path
            // too, so the pin is still there after the program closes.
            .filter(|a| matches!(a.source, "Dock" | "Folder" | discovery::RUNNING))
            .map(|a| std::path::PathBuf::from(&a.icon));
        let mut item = storage::DockItem::app(id, path);
        if folder {
            item.kind = ItemKind::Folder
        }
        self.bar.pins.insert(at, item)
    }
    fn toggle_pin(&mut self, id: String) {
        if self.bar.pins.remove(&id) {
            self.bar.status = "Removed from Dock".into()
        } else if self.pin_app(&id, usize::MAX) {
            self.bar.status = "Pinned to Dock".into()
        } else {
            self.bar.status = format!("Dock full ({} items)", storage::MAX_PINS);
            return;
        }
        self.pin_changed()
    }
    /// Add a built-in shortcut or widget at `at`, or take it off the Dock
    /// if it is already there.
    pub fn toggle_item(&mut self, id: &str, at: usize) {
        let changed = self.bar.pins.remove(id)
            || storage::DockItem::built_in(id).is_some_and(|item| self.bar.pins.insert(at, item));
        if changed {
            self.pin_changed()
        }
    }
    pub fn add_spacer(&mut self, style: SpacerStyle, at: usize) {
        let spacer = self.bar.pins.new_spacer(style);
        if self.bar.pins.insert(at, spacer) {
            self.pin_changed()
        }
    }
    /// Open Search to pick an app or a folder for the Dock, on the display
    /// the request came from. The item goes to slot `at`.
    pub fn add_app(&mut self, at: usize) -> Result<()> {
        self.dismiss_popup();
        self.bar.enter_pin_mode(at);
        if self.visible {
            // Already open: the same bar turns to picking, where it is.
            self.place_search(self.search_home());
            self.search.dirty = true;
            return self.rest(SEARCH);
        }
        self.rest(SEARCH)?;
        self.open(false)
    }
    fn drop_files(&mut self, (x, files): (i32, Vec<std::path::PathBuf>)) {
        self.dismiss_popup();
        let scale = self.scale(DOCK);
        let dock = self.dock_mut();
        dock.drop_x = None;
        dock.drop_on = None;
        let mut at = dock.insertion(x as f32 / scale);
        self.mark_docks();
        let mut changed = false;
        for path in files {
            if self.bar.pins.0.len() >= storage::MAX_PINS {
                break;
            }
            let Some(app) = discovery::dropped(&path) else {
                continue;
            };
            let mut item = storage::DockItem::app(app.id.clone(), Some(path));
            if app.source == "Folder" {
                item.kind = ItemKind::Folder
            }
            if !self.bar.pins.insert(at, item) {
                // It is on the Dock already, and shows where.
                self.dock_mut().nod(&app.id);
                continue;
            }
            if !self.bar.inventory.apps.iter().any(|a| a.id == app.id) {
                self.bar.inventory.apps.push(app);
            }
            at += 1;
            changed = true;
        }
        if changed {
            self.pin_changed();
            self.refresh_windows();
            self.scan()
        }
    }
    fn app_action(&mut self, a: &discovery::Application, action: Action, args: &str) -> bool {
        let ok = match action {
            // A folder comes up in Files at once, and nothing is started.
            Action::New | Action::Primary
                if a.source == "Folder" && args.is_empty() && self.uses_files() =>
            {
                self.open_folder(std::path::Path::new(&a.target))
            }
            Action::Primary | Action::New | Action::Admin => {
                let (a, args) = (a.clone(), args.to_owned());
                hand_off(OpenFailure::Open, move || {
                    shell::handled(a.execute(
                        action != Action::Primary,
                        &args,
                        action == Action::Admin,
                    ))
                })
            }
            Action::Quit => a.close_windows() > 0,
            Action::Location => {
                a.source != "MSIX" && self.show_in_folder(std::path::Path::new(&a.target))
            }
            _ => false,
        };
        if !ok {
            self.bar.status = if action == Action::Location {
                "No file location available"
            } else {
                "Unable to complete this action"
            }
            .into();
        }
        ok
    }
    pub fn dock_app(&mut self, i: usize, action: Action) -> Result<()> {
        let Some(tile) = self
            .dock()
            .apps
            .get(i.wrapping_sub(self.dock().suite_count()))
        else {
            return Ok(());
        };
        let (id, kind) = (tile.id.clone(), tile.kind);
        match kind {
            ItemKind::Spacer => return Ok(()),
            ItemKind::Shortcut | ItemKind::Widget => return self.item_click(&id),
            ItemKind::App | ItemKind::Folder => {}
        }
        if action == Action::Pin {
            self.toggle_pin(id);
            return Ok(());
        }
        let app = self.bar.inventory.apps.iter().find(|a| a.id == id).cloned();
        if let Some(a) = app {
            // Dock windows never take activation. A second click on the
            // foreground app should minimize that window, leaving Search
            // and explicit New Window commands alone.
            if self.bar.writable && action == Action::Primary {
                let foreground = unsafe { GetForegroundWindow() };
                if a.windows.iter().any(|&(raw, pid)| {
                    raw == foreground.0 as usize && discovery::window_ok(raw, pid)
                }) && unsafe { !IsIconic(foreground).as_bool() }
                {
                    unsafe {
                        let _ = ShowWindowAsync(foreground, SW_MINIMIZE);
                    }
                    return Ok(());
                }
            }
            if self.app_action(&a, action, "") {
                if matches!(action, Action::Primary | Action::New | Action::Admin) {
                    if let Some(i) = self.bar.inventory.apps.iter().position(|v| v.id == a.id) {
                        self.bar
                            .search
                            .record(i as u32, "", (search::timestamp() / 86400) as u32);
                        self.bar.persist();
                        self.bar.home();
                        self.search.dirty = true
                    }
                }
                return Ok(());
            }
        } else {
            self.bar.status = "Pinned item unavailable".into()
        }
        self.search_on = Some(self.dock_at);
        self.rest(SEARCH)?;
        self.open(false)
    }
    pub fn suite(&mut self, i: usize) -> Result<()> {
        // What a Dock opens, opens on that Dock's display.
        self.search_on = Some(self.dock_at);
        match i {
            0 => {
                self.aim_notch();
                self.toggle_voice_click(voice::pipeline::Mode::Dictate)
            }
            1 => self.capture(0)?,
            2 => self.open(false)?,
            3 => return self.show_settings(),
            _ => self.open_hub(),
        }
        Ok(())
    }
    fn copy_result(&mut self, text: &str, paste: bool, stay: bool) -> Result<()> {
        if copy(self.search.hwnd(), text).is_err() {
            self.bar.status = "Clipboard busy. Try again.".into();
            return Ok(());
        }
        if stay {
            self.bar.status = "Copied".into();
            return Ok(());
        }
        self.close(true, paste)
    }
    /// Enter while picking for the Dock: add the selected app or folder at
    /// the slot asked for, and stay open for the next one.
    fn pin_selected(&mut self, at: usize) {
        let Some(app) = self.bar.selected().and_then(|e| self.bar.app(e)) else {
            return;
        };
        let id = app.id.clone();
        if self.bar.pins.position(&id).is_some() {
            self.bar.status = "Already on the Dock".into()
        } else if self.pin_app(&id, at) {
            // The next one goes in after it.
            self.bar.pinning = Some(at.saturating_add(1));
            self.pin_changed();
            self.bar.status = "Added to Dock".into()
        } else {
            self.bar.status = format!("Dock full ({} items)", storage::MAX_PINS)
        }
    }
    // A browser handoff has no voice job to wait for or finish.
    pub(super) fn search_web(&mut self, open: impl FnOnce(&str, &str) -> bool) -> Result<()> {
        // The row under the results searches for what was typed.
        // The command found by name asks for a term first.
        if self.bar.argument.is_none() && !self.bar.web_row {
            self.bar.argument = Some(String::new());
            return Ok(());
        }
        let term = self
            .bar
            .argument
            .as_deref()
            .unwrap_or(&self.bar.query)
            .trim();
        if term.is_empty() {
            self.bar.status = "Enter a search term".into();
            return Ok(());
        }
        let encoded = term
            .bytes()
            .map(|b| format!("%{b:02X}"))
            .collect::<String>();
        if !open(&format!("https://www.bing.com/search?q={encoded}"), "") {
            self.bar.status = "Browser unavailable".into();
            return Ok(());
        }
        self.bar.remember();
        self.close(false, false)
    }
    fn invoke(&mut self, action: Action) -> Result<()> {
        use Action::*;
        self.search.dirty = true;
        self.bar.dismiss_menu();
        self.bar.status.clear();
        if action == Preferences {
            return self.show_settings();
        }
        if let Category(group, filter) = action {
            self.bar.choose_filter(group, filter);
            return Ok(());
        }
        if let Some(at) = self.bar.pinning {
            if action == Primary {
                self.pin_selected(at)
            }
            return Ok(());
        }
        if action == Look {
            // The keys are in the results then, where Space goes back.
            self.access.in_results |= self.look_at_result();
            return Ok(());
        }
        if action == Alias {
            if self.bar.selected().is_some() && self.bar.answer.is_none() {
                self.bar.aliasing = true;
                self.bar.argument = Some(String::new())
            }
            return Ok(());
        }
        if self.bar.aliasing {
            if let (Some(id), Some(text)) = (self.bar.search.enter(), self.bar.argument.as_deref())
            {
                self.bar.search.alias(id, text);
                self.bar.persist()
            }
            self.bar.set("");
            return Ok(());
        }
        if let Some(a) = &self.bar.answer {
            let text = if let Some(n) = a.rgb.filter(|_| !matches!(action, Primary | Paste)) {
                launcher::colors(n)[match action {
                    Hex => 0,
                    Hsl => 2,
                    _ => 1,
                }]
                .clone()
            } else {
                match action {
                    Expression => self.bar.query.clone(),
                    Equation => format!("{} = {}", self.bar.query, a.text),
                    _ => a.text.to_string(),
                }
            };
            return self.copy_result(&text, action == Paste, !matches!(action, Primary | Paste));
        }
        let Some(e) = self.bar.selected() else {
            return Ok(());
        };
        if let Some(id) = self.bar.artifact(e).map(|a| a.id) {
            return self.invoke_artifact(id, action);
        }
        let app = self.bar.app(e).cloned();
        if matches!(action, Name | Path) {
            let text = if action == Name {
                e.title.to_string()
            } else {
                app.map_or_else(|| e.target.to_string(), |a| a.target)
            };
            return self.copy_result(&text, false, true);
        }
        if action == Location && self.bar.file_actions(e) {
            let path = std::path::PathBuf::from(&*e.target);
            if !self.show_in_folder(&path) {
                self.bar.status = "Unable to show this file in its folder".into();
                return Ok(());
            }
            return self.close(false, false);
        }
        if let Some(a) = app {
            if action == Pin {
                self.toggle_pin(a.id);
                return Ok(());
            }
            let args = self.bar.argument.clone().unwrap_or_default();
            if !self.app_action(&a, action, &args) {
                return Ok(());
            }
            if matches!(action, New | Primary | Admin) {
                self.bar.remember()
            }
            return self.close(false, false);
        }
        if e.kind == Kind::Command {
            match e.target.as_ref() {
                "dispatch" | "dispatch-claude" | "dispatch-codex" => {
                    let harness = match e.target.as_ref() {
                        "dispatch-claude" => AgentHarness::Claude,
                        "dispatch-codex" => AgentHarness::Codex,
                        _ => self.bar.prefs.default_agent_harness,
                    };
                    return self.open_dispatch(harness);
                }
                "uuid" => return self.copy_result(&search::invoke_uuid(), false, false),
                "dictate" => {
                    self.bar.remember();
                    self.close(true, false)?;
                    self.toggle_voice_click(voice::pipeline::Mode::Dictate);
                    return Ok(());
                }
                "sablefiles" => {
                    self.bar.remember();
                    self.close(false, false)?;
                    self.open_sable_files();
                    return Ok(());
                }
                "captures" => {
                    self.bar.remember();
                    return self.show_settings_tab(Some(webview_settings::CAPTURES_PAGE));
                }
                "memories" => {
                    self.bar.remember();
                    return self.show_settings_tab(Some(memory::PAGE));
                }
                "answers" => {
                    self.bar.remember();
                    return self.show_settings_tab(Some(answers::PAGE));
                }
                "ask" => {
                    self.bar.remember();
                    self.close(true, false)?;
                    self.toggle_voice_click(voice::pipeline::Mode::Ask { web_search: false });
                    return Ok(());
                }
                launcher::ASK => {
                    // As with the web: the row asks what was typed, and the
                    // command found by name asks for the words first.
                    if self.bar.argument.is_none() && !self.bar.ask_row {
                        self.bar.argument = Some(String::new());
                        return Ok(());
                    }
                    let words = self.bar.argument.as_deref().unwrap_or(&self.bar.query);
                    let words = words.trim().to_owned();
                    if words.is_empty() {
                        self.bar.status = "Type a question or request".into();
                        return Ok(());
                    }
                    self.bar.remember();
                    // The app that was in front is in front again, so "this
                    // window" is the one the person means.
                    self.close(true, false)?;
                    self.ask_typed(words);
                    return Ok(());
                }
                "circle" => {
                    self.bar.remember();
                    self.close(true, false)?;
                    return self.capture(4);
                }
                "editclip" => {
                    let seq = clipboard::sequence();
                    self.bar.remember();
                    self.close(true, false)?;
                    if seq == 0 {
                        self.notice("Nothing copied yet. Copy some text first.");
                    } else {
                        self.toggle_voice_click(voice::pipeline::Mode::EditClipboard(seq));
                    }
                    return Ok(());
                }
                "voiceweb" => {
                    self.bar.remember();
                    self.close(true, false)?;
                    self.toggle_voice_click(voice::pipeline::Mode::Ask { web_search: true });
                    return Ok(());
                }
                "web" => return self.search_web(launch),
                "hub" => self.open_default_tab(),
                target @ ("capture" | "screen" | "ocr") => {
                    let mode = match target {
                        "capture" => 0,
                        "screen" => 1,
                        _ => 2,
                    };
                    // The app that was in front is in front again before
                    // the screen is frozen.
                    self.bar.remember();
                    self.close(true, false)?;
                    return self.capture(mode);
                }
                "record" => {
                    self.bar.remember();
                    self.close(true, false)?;
                    return self.record_screen();
                }
                "recordregion" => {
                    self.bar.remember();
                    self.close(true, false)?;
                    return self.capture(3);
                }
                _ => {
                    return Ok(());
                }
            }
            self.bar.remember();
            return self.close(true, false);
        }
        if let Some(i) =
            launcher::control(e).filter(|_| action == Primary && self.bar.primary() != "Open")
        {
            let level = matches!(i, 3 | 9);
            if level && self.bar.argument.is_none() {
                self.bar.argument = Some(String::new());
                return Ok(());
            }
            let value = self.bar.argument.clone().unwrap_or_default();
            if level
                && !value
                    .trim()
                    .trim_end_matches('%')
                    .parse::<u32>()
                    .is_ok_and(|v| v <= 100)
            {
                self.bar.status = "Enter a level from 0 to 100".into();
                return Ok(());
            }
            if !self.bar.writable {
                return Ok(());
            }
            self.change_control(i, value);
            return Ok(());
        }
        if self.bar.missing(e) {
            self.bar.refresh();
            return Ok(());
        }
        let opened = if self.bar.file_actions(e) {
            self.bar.open_file(e)
        } else {
            launch(&e.target, "")
        };
        if !opened {
            self.bar.status = "Unable to open on this PC".into();
            return Ok(());
        }
        self.bar.remember();
        self.close(false, false)
    }
    /// Carry out an action on the capture selected in Search.
    fn invoke_artifact(&mut self, id: u64, action: Action) -> Result<()> {
        use Action::*;
        match action {
            Name | Path => {
                let text = self.bar.shelf.get(id).map(|a| match (action, &a.file) {
                    (Path, Some(file)) => file.display().to_string(),
                    _ => a.title.to_string(),
                });
                return self.copy_result(&text.unwrap_or_default(), false, true);
            }
            Alias | Paste | New | Admin | Pin | Settings => return Ok(()),
            // Deleting leaves Search open, on what is left.
            Delete => return self.shelf_action(id, action),
            _ => {}
        }
        self.shelf_action(id, action)?;
        // Opened, copied, pinned or shown: the app that was in front gets
        // the focus back, ready for a paste. Opening Editor/Explorer keeps focus.
        self.close(!matches!(action, Primary | Location | Annotate), false)
    }
    fn preview(&mut self) -> Result<()> {
        self.bar.expand();
        self.bar.dismiss_menu();
        self.bar.toggle_preview();
        self.place_search(self.search_home());
        self.rest(SEARCH)?;

        Ok(())
    }
    fn tab(&mut self) -> Result<()> {
        if self
            .bar
            .selected()
            .is_some_and(|e| self.bar.file_actions(e))
        {
            return Ok(());
        }
        if self.bar.selected().is_none() && self.bar.answer.is_none() {
            return Ok(());
        }
        if self.bar.aliasing {
            self.bar.aliasing = false;
            self.bar.argument = None
        } else if self
            .bar
            .selected()
            .is_some_and(|e| matches!(e.kind, Kind::Settings | Kind::Toggle))
            && self.bar.answer.is_none()
        {
            return self.invoke(Action::Settings);
        } else if self.bar.argument.take().is_none() {
            self.bar.argument = Some(String::new())
        }
        Ok(())
    }
    pub(crate) fn key(&mut self, v: u16) -> Result<()> {
        self.search.dirty = true;
        let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
        let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
        let key = VIRTUAL_KEY(v);
        if key == VK_ESCAPE && self.edit_review.is_some() {
            self.decide_edit(voice::pipeline::EditChoice::Cancel);
            return Ok(());
        }
        if key == VK_ESCAPE && self.write_reply.is_some() {
            self.decide_write(false);
            return Ok(());
        }
        if (ctrl && key == VK_V) || (shift && key == VK_INSERT) {
            if let Some(text) = clipboard::read_text(self.search.hwnd(), 1024) {
                self.bar.paste(&text);
            }
            return Ok(());
        }
        if self.bar.argument.is_none() && self.bar.selection().is_some() {
            let cut = (ctrl && key == VK_X) || (shift && key == VK_DELETE);
            if cut || (ctrl && !shift && matches!(key, VK_C | VK_INSERT)) {
                if clipboard::text(self.search.hwnd(), self.bar.selected_text()).is_ok() && cut {
                    self.bar.edit(None, false)
                }
                return Ok(());
            }
        }
        // Picking for the Dock: type, move, Enter to add, Esc to close.
        // Nothing opens, copies or takes an argument.
        if self.bar.pinning.is_some()
            && !(matches!(
                key,
                VK_ESCAPE
                    | VK_UP
                    | VK_DOWN
                    | VK_BACK
                    | VK_LEFT
                    | VK_RIGHT
                    | VK_HOME
                    | VK_END
                    | VK_DELETE
            ) || (key == VK_RETURN && !ctrl)
                || (key == VK_A && ctrl && !shift))
        {
            return Ok(());
        }
        if !ctrl && !shift && self.look_key(key) {
            return Ok(());
        }
        // Typing is in the field, and the arrows are in the results. A
        // screen reader reads whichever it is.
        self.access.in_results = match key {
            VK_UP | VK_DOWN => true,
            VK_LEFT | VK_RIGHT => self.bar.sideways(),
            VK_CONTROL | VK_SHIFT | VK_MENU | VK_RETURN => self.access.in_results,
            _ => false,
        };
        // A compact Search shows its field alone. A key that acts on the
        // list uncovers it first, so nothing unseen is ever opened.
        if self.bar.collapsed()
            && (matches!(key, VK_UP | VK_DOWN | VK_RETURN | VK_TAB)
                || (ctrl && (key == VK_K || key == VK_C || (key == VK_A && shift))))
        {
            self.bar.expand();
            return Ok(());
        }
        match key {
            _ if ctrl
                && !shift
                && (0x30..=0x35).contains(&v)
                && unsafe { GetKeyState(VK_MENU.0 as i32) } >= 0 =>
            {
                self.bar.filter_key((v - 0x30) as usize);
            }
            VK_OEM_2 if ctrl && !shift && unsafe { GetKeyState(VK_MENU.0 as i32) } >= 0 => {
                if self.bar.menu.is_some() {
                    self.bar.dismiss_menu()
                } else {
                    self.bar.show_filters()
                }
            }
            VK_OEM_COMMA if ctrl => return self.show_settings(),
            VK_A if ctrl && !shift && self.bar.argument.is_none() => {
                self.bar.move_cursor(usize::MAX);
                self.bar.select_all = true;
                self.bar.reset_blink()
            }
            // The Shelf's cards stand side by side, and so do the tiles and
            // controls of the empty state.
            VK_LEFT | VK_RIGHT if self.bar.sideways() && self.bar.menu.is_none() => {
                self.bar.go(if key == VK_LEFT { -1 } else { 1 }, 0)
            }
            VK_LEFT | VK_RIGHT | VK_HOME | VK_END if self.bar.argument.is_none() => {
                let b = &mut self.bar;
                let to = match key {
                    VK_HOME => 0,
                    VK_END => usize::MAX,
                    VK_LEFT if !shift && b.selection().is_some() => b.selection().unwrap().0,
                    VK_RIGHT if !shift && b.selection().is_some() => b.selection().unwrap().1,
                    VK_LEFT => b.cursor.saturating_sub(1),
                    _ => b.cursor + 1,
                };
                if shift {
                    b.extend(to)
                } else {
                    b.move_cursor(to)
                }
            }
            VK_DELETE if self.bar.argument.is_none() => self.bar.edit(None, false),
            VK_P if ctrl => self.preview()?,
            VK_C if ctrl => {
                let action = match (self.bar.answer.as_ref().map(|a| a.rgb.is_some()), shift) {
                    (Some(true), true) => Action::Hsl,
                    (Some(true), false) => Action::Hex,
                    (Some(false), true) => Action::Equation,
                    (Some(false), false) => Action::Expression,
                    (None, true) => Action::Path,
                    (None, false) => Action::Name,
                };
                return self.invoke(action);
            }
            VK_A if ctrl && shift => return self.invoke(Action::Alias),
            VK_ESCAPE => {
                if self.bar.menu.is_some() {
                    self.bar.dismiss_menu();
                    self.bar.hover.target = None;
                    self.bar.pressed = None;
                    self.bar.blink = 0.;
                    // The panel is a layer inside Search, so focus stays on its HWND.
                    if self.visible {
                        unsafe {
                            let _ = SetFocus(Some(self.search.hwnd()));
                        }
                    }
                    return Ok(());
                }
                self.bar.aliasing = false;
                if self.bar.argument.take().is_none() {
                    if self.bar.search.shelf_type.is_some() {
                        self.bar.choose_category(SearchCategory::Shelf);
                        return Ok(());
                    }
                    if self.bar.category != SearchCategory::All {
                        self.bar.choose_category(SearchCategory::All);
                        return Ok(());
                    }
                    return self.close(true, false);
                }
            }
            VK_UP | VK_DOWN => {
                let dir = if key == VK_UP { -1 } else { 1 };
                if let Some(m) = &mut self.bar.menu {
                    m.navigate(dir)
                } else if self.bar.argument.is_none() && self.bar.answer.is_none() {
                    self.bar.go(0, dir)
                }
            }
            VK_RETURN => {
                let a = if ctrl {
                    if self.bar.answer.is_some() {
                        Action::Paste
                    } else if self.bar.selected().and_then(|e| self.bar.app(e)).is_some() {
                        Action::New
                    } else if self.bar.looks_at().is_some() {
                        Action::Location
                    } else {
                        Action::Settings
                    }
                } else {
                    // What cannot be undone asks for a second Enter.
                    if self
                        .bar
                        .menu
                        .as_mut()
                        .is_some_and(|m| m.arm(m.selected, now()))
                    {
                        return Ok(());
                    }
                    self.bar.action()
                };
                return self.invoke(a);
            }
            VK_TAB => {
                self.bar.dismiss_menu();
                return self.tab();
            }
            VK_K if ctrl => {
                if self.bar.menu.is_none() {
                    self.bar.show_menu(None)
                } else {
                    self.bar.dismiss_menu()
                }
            }
            VK_BACK => {
                if let Some(a) = &mut self.bar.argument {
                    a.pop();
                } else {
                    self.bar.edit(None, true)
                }
            }
            _ => {}
        }
        Ok(())
    }
    /// A key came down in Search, or is `held`. True where it may also be
    /// typed: a space that looks into a result, or goes back from it, is not.
    pub fn search_key(&mut self, key: u16, held: bool) -> Result<bool> {
        let space = key == VK_SPACE.0;
        let looked = space && self.bar.is_looked_into();
        let looks = looked || space && self.access.in_results && self.bar.looks_at().is_some();
        // Held down it is one press.
        if !(looks && held) {
            self.key(key)?
        }
        Ok(!looked && !(space && self.bar.is_looked_into()) && !(looks && held))
    }
    /// What a key does to the file that is looked at in Search, or for one to
    /// be looked at. False where it does what it always does. In the field a
    /// space is a space: it looks into a result once the arrows chose one.
    fn look_key(&mut self, key: VIRTUAL_KEY) -> bool {
        if self.bar.menu.is_some() {
            return false;
        }
        if !self.bar.is_looked_into() {
            let asks = key == VK_SPACE && self.access.in_results && self.bar.argument.is_none();
            return asks && self.look_at_result();
        }
        let glides = !self.reduce;
        match key {
            VK_SPACE | VK_ESCAPE => self.bar.look_away(),
            VK_PRIOR | VK_NEXT => self.bar.look_page(key == VK_NEXT, glides),
            VK_HOME | VK_END => self.bar.look_end(key == VK_END),
            _ => return false,
        }
        true
    }
    pub(super) fn bar_click(&mut self, hit: Hit) -> Result<()> {
        match hit {
            Hit::Categories => self.bar.show_filters(),
            Hit::Filter(group) => self.bar.toggle_category(group),
            Hit::ClearQuery => self.bar.set(""),
            Hit::Input => {
                self.bar.argument = None;
                self.bar.aliasing = false;
            }
            Hit::Esc => return self.key(VK_ESCAPE.0),
            Hit::Row(i) | Hit::Toggle(i) => {
                let old = self.bar.search.index();
                if old != i || matches!(hit, Hit::Toggle(_)) {
                    self.bar.aliasing = false;
                    self.bar.argument = None;
                    self.bar.select(i);
                }
                if old == i || matches!(hit, Hit::Toggle(_)) {
                    return self.invoke(Action::Primary);
                }
            }
            Hit::Button(a) => return self.invoke(a),
            Hit::Tab => return self.tab(),
            Hit::Actions => self.bar.show_actions(),
            Hit::Divider => (),
            Hit::Look(on) => self.bar.look_press(on),
            Hit::Preview => return self.preview(),
            Hit::Enter | Hit::Answer | Hit::PreviewToggle => return self.invoke(self.bar.action()),
            Hit::Menu(i) => {
                if let Some(m) = &mut self.bar.menu {
                    if m.arm(i, now()) {
                        return Ok(());
                    }
                    let action = m.rows[i].action;
                    return self.invoke(action);
                }
            }
        }
        Ok(())
    }
    pub(super) fn island_click(&mut self, k: Control) -> Result<()> {
        match k {
            Control::Steps
            | Control::Jobs
            | Control::StopRun
            | Control::Undo
            | Control::Offer
            | Control::Answer(_)
            | Control::Dismiss => self.deed_press(k),
            Control::FollowUp => self.follow_up(),
            Control::AskHistory => return self.show_settings_tab(Some(answers::PAGE)),
            Control::Source(i) => {
                let address = self.island().sources.get(i).map(|s| s.1.clone());
                if let Some(url) = address.filter(|url| answers::safe_address(url)) {
                    if !launch(&url, "") {
                        self.notice(
                            "Couldn’t open your browser. Choose a default one in Windows Settings.",
                        )
                    }
                }
            }
            Control::EditApply => self.decide_edit(voice::pipeline::EditChoice::Apply),
            Control::EditCopy => self.decide_edit(voice::pipeline::EditChoice::Copy),
            Control::EditCancel => self.decide_edit(voice::pipeline::EditChoice::Cancel),
            Control::EditCompare => self.compare_edit(),
            Control::VoiceEngine => {
                let mode = if self.bar.prefs.voice_mode == VoiceMode::Cloud {
                    VoiceMode::Local
                } else {
                    VoiceMode::Cloud
                };
                self.patch_settings(serde_json::json!({"voice_mode":mode}))?;
            }
            Control::ChooseStyle(style) => {
                if self.island().style_open
                    && self.voice_engine.is_recording()
                    && self.voice_engine.mode() == Some(voice::pipeline::Mode::Dictate)
                {
                    self.island_mut().style_open = false;
                    self.session_style = Some(style);
                    self.restyle_dictation();
                }
            }
            Control::CircleReference => return self.capture(4),
            Control::VoiceStyle => {
                if self.voice_engine.is_recording()
                    && self.voice_engine.mode() == Some(voice::pipeline::Mode::Dictate)
                {
                    self.island_mut().style_open = true;
                    self.mark_notches();
                    return Ok(());
                }
                // The Hub changes the saved default only when voice is idle.
                if self.voice_engine.is_active() || self.island().state != State::Expanded {
                    return Ok(());
                }
                let style = match self.bar.prefs.voice_cleanup_style {
                    CleanupStyle::Clean => CleanupStyle::Concise,
                    CleanupStyle::Concise => CleanupStyle::Email,
                    CleanupStyle::Email => CleanupStyle::Code,
                    CleanupStyle::Code => CleanupStyle::ConciseCode,
                    CleanupStyle::ConciseCode => CleanupStyle::Notes,
                    CleanupStyle::Notes => CleanupStyle::Formal,
                    CleanupStyle::Formal => CleanupStyle::Casual,
                    CleanupStyle::Casual => CleanupStyle::Raw,
                    CleanupStyle::Raw => CleanupStyle::Clean,
                };
                self.patch_settings(serde_json::json!({"voice_cleanup_style":style}))?;
            }
            // Held controls. `mouse` follows the pointer and applies on release.
            Control::Scrub | Control::Level(_) => {}
            Control::Expand => self.open_default_tab(),
            Control::StopTimer(id) => {
                if self.notebook.stop_timer(id) {
                    self.ui.dirty = true;
                    self.sync_countdown();
                } else if self.notebook.timer().is_some_and(|n| n.id == id) {
                    self.notice("Couldn’t stop the timer. Try again.")
                }
            }
            Control::Tab(i) => {
                let island = self.island_mut();
                if i != 3 {
                    island.agents.approval = None;
                }
                island.tab = i;
                island.tray.power = false;
                island.tray.armed = None;
                if i == 4 {
                    self.refresh_tray();
                }
                self.open_hub_widgets()
            }
            Control::Settings => {
                self.island_state(State::Rest);
                return self.show_settings();
            }
            Control::Widget(i) => return self.hub_widget(i),
            Control::TrayItem(i, menu) => self.tray_action(Some((i, menu))),
            Control::HiddenIcons => {
                self.island_mut().tray.power = false;
                self.tray_action(None)
            }
            Control::PowerOptions => self.power_panel(),
            Control::PowerChoice(i) => self.power_choice(i),
            Control::TrayPage => self.island_mut().tray.next(),
            Control::Dispatch => return self.open_dispatch(self.bar.prefs.default_agent_harness),
            Control::AgentPage => {
                let a = &mut self.island_mut().agents;
                a.page = (a.page + 1) % a.pages()
            }
            Control::Decision(at, yes) => self.agent_action(at, Some(yes)),
            Control::Review(action) => self.review_press(action, false),
            Control::WriteDecision(approve) => self.decide_write(approve),
            Control::FocusAgent(at) => self.agent_action(at, None),
            Control::Item(i) => return self.shelf_menu(self.notch_at, i),
            Control::History(back) => {
                if back {
                    let amount = self.island().transcript_lines.saturating_sub(1).max(1) as f32;
                    self.island_mut().scroll_preview(amount);
                } else {
                    self.island_mut().scroll = None;
                }
                self.hold_answer();
                self.mark_notches();
            }
            Control::Close | Control::Accept if self.island().recording_controls() => {
                self.stop_recording(k == Control::Accept);
            }
            Control::Close if self.island().state != State::Active => {
                self.island_state(State::Rest);
            }
            Control::Accept if self.island().state != State::Active => {}
            Control::Close => {
                if self.island().is_reply() {
                    if self.voice_engine.is_active() {
                        self.cancel_voice_inner(false);
                    } else {
                        self.clear_active_voice_notch();
                    }
                } else if self.voice_engine.is_active() {
                    self.cancel_voice();
                } else {
                    self.island_state(State::Rest);
                }
            }
            Control::Accept => {
                if self.island().is_reply() {
                    let answer = self.island().live_preview.as_ref().unwrap().text.clone();
                    let ok = clipboard::text(self.search.hwnd(), &answer).is_ok();
                    self.island_mut().answer_status = if ok {
                        "Answer copied"
                    } else {
                        "Clipboard busy"
                    }
                    .into();
                    self.mark_notches();
                } else if self.voice_engine.is_recording() {
                    self.finish_voice();
                } else if self.voice_engine.is_active() {
                    self.cancel_voice();
                } else {
                    self.island_state(State::Glance);
                }
            }
            Control::Command(2) => {
                let panel = self.island_mut();
                panel.tab = 0;
                // "Now playing" leads to the full player, however the Hub
                // shares itself between the player and the favourites.
                panel.alternate_hub =
                    (panel.prefer_shortcuts || panel.beside) && !panel.player.title.is_empty();
                self.open_hub_widgets()
            }
            Control::SwitchHub => {
                let panel = self.island_mut();
                panel.alternate_hub = !panel.alternate_hub;
                panel.hover.target = None;
            }
            Control::HubShortcut(i) => {
                let action = match self.bar.prefs.hub_items.get(i).cloned() {
                    Some(HubItem::Action(action)) => action,
                    Some(HubItem::Pin(id)) => {
                        self.island_state(State::Rest);
                        return self.hub_pin(&id);
                    }
                    Some(HubItem::Control(id)) => return self.quick_control(settings::slot(id)),
                    Some(HubItem::Timer(minutes)) => {
                        if self
                            .notebook
                            .start_timer(String::new(), minutes as u64 * 60_000)
                        {
                            self.ui.dirty = true;
                            self.island_state(State::Rest)
                        }
                        self.mark_notches();
                        return Ok(());
                    }
                    None => return Ok(()),
                };
                match action {
                    HubAction::Search => {
                        self.search_on = Some(self.notch_at);
                        self.island_state(State::Rest);
                        return self.open(false);
                    }
                    HubAction::Ask => {
                        self.toggle_voice_click(voice::pipeline::Mode::Ask { web_search: false })
                    }
                    HubAction::Dictate => self.toggle_voice_click(voice::pipeline::Mode::Dictate),
                    HubAction::Capture => {
                        return self.trigger_hotkey_action(HotkeyAction::CaptureRegion)
                    }
                    HubAction::ReadText => {
                        return self.trigger_hotkey_action(HotkeyAction::CaptureOcr)
                    }
                    HubAction::Circle => return self.trigger_hotkey_action(HotkeyAction::Circle),
                    HubAction::Settings => {
                        self.island_state(State::Rest);
                        return self.show_settings();
                    }
                    HubAction::Tray => return self.island_click(Control::Tab(4)),
                    HubAction::Agents => return self.island_click(Control::Tab(3)),
                }
            }
            Control::Media(i) => self.media(i),
            Control::Command(i) => {
                // The Notch opens Search on its own display.
                self.search_on = Some(self.notch_at);
                if i == 0 {
                    self.toggle_voice_click(voice::pipeline::Mode::Dictate)
                } else {
                    self.open(false)?
                }
            }
            Control::CustomizeStrip => return self.strip_menu(),
            Control::Quick(i) => {
                let Some((id, _, _)) = self.island().quick(i) else {
                    return Ok(());
                };
                let id = *id;
                return self.quick_control(id);
            }
        }
        // The Shelf may have just come into view.
        self.shelf_thumbs();
        Ok(())
    }
    /// Carry out a quick control, by its slot: flip a switch, press a key,
    /// or open Search on the slider that sets it.
    fn quick_control(&mut self, id: usize) -> Result<()> {
        if matches!(id, 0..=2 | 12) && self.bar.states[id] != "Settings" {
            self.change_control(id, String::new());
            return Ok(());
        }
        use hardware::{Action as Change, MediaKey, Power};
        match id {
            11 => {
                launch("ms-settings:network-ethernet", "");
                return Ok(());
            }
            // The device list lives on the Hardware page.
            7 => return self.show_settings(),
            13 => {
                self.quick_action(Change::Media {
                    key: MediaKey::PlayPause,
                });
                return Ok(());
            }
            14 | 15 => {
                self.quick_action(Change::Power {
                    kind: if id == 14 {
                        Power::Lock
                    } else {
                        Power::DisplayOff
                    },
                    confirmed: false,
                });
                return Ok(());
            }
            _ => {}
        }
        self.bar.set(match id {
            0 => "wifi",
            1 => "bluetooth",
            2 => "dark",
            3 => "bright",
            _ => "volume",
        });
        self.search_on = Some(self.notch_at);
        self.rest(SEARCH)?;
        self.open(false)?;
        self.shelf_thumbs();
        Ok(())
    }
    /// Open a Dock item from the Hub, the way a click on the Dock would.
    fn hub_pin(&mut self, id: &str) -> Result<()> {
        let Some(kind) = self.bar.pins.0.iter().find(|p| p.id == id).map(|p| p.kind) else {
            return Ok(());
        };
        match kind {
            ItemKind::Shortcut | ItemKind::Widget => self.item_click(id),
            ItemKind::App | ItemKind::Folder => {
                let app = self.bar.inventory.apps.iter().find(|a| a.id == id).cloned();
                if let Some(app) = app {
                    self.app_action(&app, Action::Primary, "");
                }
                Ok(())
            }
            ItemKind::Spacer => Ok(()),
        }
    }
    /// The Hub's favourites as each Notch draws them: a name, a picture
    /// and, for a switch, whether it is on.
    pub fn hub_tiles(&self) -> Vec<island::HubTile> {
        use island::HubIcon;
        let images = self.bar.icons.as_ref().map(|c| &c.images);
        let state = |id| self.bar.network.available(&self.bar.states, id);
        let pin = |id: &str| {
            let kind = self.bar.pins.0.iter().find(|p| p.id == id).map(|p| p.kind);
            let name = match kind {
                Some(ItemKind::App | ItemKind::Folder) => self
                    .bar
                    .inventory
                    .apps
                    .iter()
                    .find(|a| a.id == id)
                    .map(|a| a.name.clone()),
                Some(_) => shortcuts::find(id).map(|s| s.name.to_owned()),
                None => None,
            };
            let icon = images.and_then(|i| i.get(id).cloned()).map_or(
                HubIcon::Glyph(if kind == Some(ItemKind::Folder) {
                    Glyph::Folder
                } else {
                    Glyph::External
                }),
                HubIcon::Image,
            );
            (name, icon)
        };
        let items = self.bar.prefs.hub_items.iter();
        items.map(|item| hub_tile(item, state, pin)).collect()
    }
    /// Hand every Notch the favourites as they stand: after a setting, an
    /// icon, a switch or the Dock's items changed.
    pub fn sync_hub(&mut self) {
        let tiles = self.hub_tiles();
        for screen in &mut self.screens {
            if let Some((surface, island)) = &mut screen.notch {
                if island::hub_tiles_equal(&island.hub, &tiles) {
                    continue;
                }
                island.hub = tiles.clone();
                surface.dirty = true
            }
        }
        self.open_hub_widgets()
    }
    fn mouse(&mut self, role: Role, msg: &MSG) -> Result<()> {
        let id = msg.message;
        if role != Role::Menu && matches!(id, WM_LBUTTONDOWN | WM_RBUTTONDOWN) {
            self.dismiss_popup()
        }
        if role == Role::Search && !self.visible {
            return Ok(());
        }
        if id == WM_MOUSEHWHEEL {
            if let Role::Notch(s) = role {
                self.hover_open = None;
                let delta = (msg.wParam.0 >> 16) as i16;
                let t = now();
                if delta != 0
                    && t - self.last_skip >= 0.30
                    && !self.screens[s].island().player.title.is_empty()
                    && self.screens[s].island().state != State::Active
                {
                    self.last_skip = t;
                    self.media(if delta > 0 { 2 } else { 0 });
                }
            }
            return Ok(());
        }
        if id == WM_MOUSEWHEEL {
            let notches = (msg.wParam.0 >> 16) as i16 as f32 / 120.;
            match role {
                Role::Search if self.bar.is_looked_into() && self.bar.menu.is_none() => {
                    self.bar.look_turn(notches, !self.reduce);
                    self.search.dirty = true
                }
                Role::Search => {
                    self.bar.wheel(notches);
                    self.bar.hover.target = None;
                    self.search.dirty = true;
                }
                Role::Notch(s) => {
                    self.preview_scroll(s, notches, false, msg.time);
                }
                Role::Dock(s) => {
                    // The wheel over the volume widget turns the volume.
                    let dock = self.screens[s].dock();
                    let over = dock
                        .index()
                        .and_then(|i| dock.apps.get(i.wrapping_sub(dock.suite_count())));
                    if over.is_some_and(|t| t.id == dock::VOLUME) {
                        self.nudge_volume(notches)
                    }
                }
                Role::Side => self.side_wheel(notches),
                _ => {}
            }
            return Ok(());
        }
        let scale = match role {
            Role::Notch(s) => self.screens[s].notch_surface().scale,
            Role::Dock(s) => self.screens[s].dock_surface().scale,
            Role::Search => self.search.scale,
            Role::Menu => self.menu.scale,
            Role::Side => self.side.scale,
        };
        let x = msg.lParam.0 as i16 as f32 / scale;
        let y = (msg.lParam.0 >> 16) as i16 as f32 / scale;
        let leave = id == LEAVE;
        let down = id == WM_LBUTTONDOWN;
        let up = id == WM_LBUTTONUP;
        let right = id == WM_RBUTTONUP;
        if id == WM_MOUSEMOVE {
            let mut track = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: msg.hwnd,
                ..Default::default()
            };
            unsafe {
                let _ = TrackMouseEvent(&mut track);
            }
        }
        if down {
            unsafe {
                let _ = SetCapture(msg.hwnd);
            }
        }
        if up && unsafe { GetCapture() } == msg.hwnd {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
        let mut cursor = IDC_ARROW;
        let mut dirty = id != WM_MOUSEMOVE;
        match role {
            Role::Notch(s) => {
                if !leave
                    && self.screens[s].island().is_reply()
                    && self.screens[s].island().hit(x, y)
                {
                    self.hold_answer();
                }
                let island = self.screens[s].island_mut();
                let (over_rail, dragging) = if leave && unsafe { GetCapture() } == msg.hwnd {
                    // WM_MOUSELEAVE has no coordinates. The captured move/up
                    // messages continue to own this drag outside the panel.
                    (false, false)
                } else {
                    island.preview_pointer(x, y, down, id == WM_MOUSEMOVE && msg.wParam.0 & 1 != 0)
                };
                if over_rail {
                    cursor = IDC_HAND;
                }
                dirty |= dragging;
                let hit = if leave || over_rail {
                    None
                } else {
                    island.control(x, y)
                };
                if id == WM_MOUSEMOVE
                    && hit == Some(Control::Expand)
                    && island.state == State::Rest
                    && island.pressed.is_none()
                    && !island.dropping
                {
                    if island.hover.target != hit {
                        self.hover_open = self
                            .bar
                            .prefs
                            .notch_trigger
                            .hover_delay(self.bar.prefs.hover_open_delay)
                            .map(|delay| (s, now() + delay));
                    }
                } else if self.hover_open.is_some_and(|(at, _)| at == s) {
                    self.hover_open = None;
                }
                dirty |= island.hover.target != hit;
                island.hover.target = hit;
                // A power choice waits for its second click only while the
                // pointer stays on it.
                if island
                    .tray
                    .armed
                    .is_some_and(|i| hit != Some(Control::PowerChoice(i)))
                {
                    island.tray.armed = None;
                    dirty = true
                }
                if hit.is_some() {
                    cursor = IDC_HAND
                }
                if down {
                    island.pressed = hit;
                    // A Shelf cell held down may be dragged out.
                    self.bar.shelf.held = match hit {
                        Some(Control::Item(i)) => Some((s, i, x, y)),
                        _ => None,
                    }
                }
                // The window has the pointer while the button is down, so
                // the hold lasts until the button comes up.
                let held_cell = self.bar.shelf.held.filter(|h| h.0 == s);
                if up {
                    self.bar.shelf.held = None
                }
                // The scrub bar and level sliders follow the pointer from the
                // press on, also once it has left the control.
                dirty |= island.drag(x);
                let held = if up { island.pressed.take() } else { None };
                let change = match held {
                    Some(Control::Level(_)) => island.release(),
                    _ => None,
                };
                self.screens[s].notch_surface_mut().dirty |= dirty;
                if held == Some(Control::Scrub) {
                    self.media.seek(self.screens[s].island().progress);
                } else if let Some(Control::Level(_)) = held {
                    if self.control.is_none() && self.bar.writable {
                        if let Some((id, value)) = change {
                            self.change_control(id, value)
                        }
                    } else {
                        // Nothing was applied, so show the real level again.
                        self.screens[s].island_mut().level = None
                    }
                } else if let Some(k) = held.filter(|k| Some(*k) == hit) {
                    if let Control::Item(i) = k {
                        if let Some(id) = self.screens[s].island().clip_at(i, x, y) {
                            self.screens[s].island_mut().clip_started = Some((id, 0.));
                            return self.shelf_action(id, Action::Primary);
                        }
                    }
                    self.island_click(k)?
                }
                if right
                    && matches!(
                        hit,
                        Some(Control::Quick(0..=2) | Control::Level(_) | Control::CustomizeStrip)
                    )
                {
                    return self.strip_menu();
                }
                if let Some(Control::HubShortcut(i)) = hit.filter(|_| right) {
                    return self.shortcut_menu(i);
                }
                if let Some(Control::TrayItem(i, _)) = hit.filter(|_| right) {
                    self.tray_action(Some((i, true)));
                }
                if let Some(Control::Item(i)) = hit.filter(|_| right) {
                    self.shelf_menu(s, i)?
                }
                if right && hit.is_none() && self.shelf_shows(s) {
                    self.shelf_space_menu()?
                }
                if let Some((_, i, px, py)) = held_cell.filter(|_| id == WM_MOUSEMOVE) {
                    // Past a few pixels it is a drag, and the click is off.
                    if (x - px).hypot(y - py) > 6. {
                        self.bar.shelf.held = None;
                        return self.drag_out(s, i);
                    }
                }
            }
            Role::Dock(s) => {
                // This display's Dock alone follows the pointer.
                let previewing = self
                    .previews
                    .tile()
                    .is_some_and(|key| cockpit::tile_of(key).0 == s);
                let menu = self.popup.is_some();
                let dock = self.screens[s].dock_mut();
                dirty |= dock.hover != Some(x) || dock.down.is_some();
                if leave && previewing && !menu {
                    // The pointer went up to the preview. The wave stays
                    // under the icon until the preview closes.
                } else if leave || menu {
                    dock.hover = None
                } else if down {
                    dock.start(x, y)
                } else {
                    dock.pointer(x, y)
                }
                let utility = (!leave && !menu).then(|| dock.utility_at(x)).flatten();
                let utility_click = up.then(|| dock.finish_utility(x)).flatten();
                let over = dock.index();
                let drag = dock.drag;
                let held = drag.and_then(|d| Some(dock.apps.get(d.from)?.id.clone()));
                let click = if up { dock.finish(x, y) } else { None };
                let tile = |n: usize| {
                    dock.apps
                        .get(n.wrapping_sub(dock.suite_count()))
                        .map(|t| (t.id.clone(), t.kind))
                };
                let under = over.and_then(tile);
                let clicked = click.and_then(tile);
                let tool = click.and_then(|n| dock.suite_slot_at(n));
                self.screens[s].dock_surface_mut().dirty |= dirty;
                if utility.is_some()
                    || over.is_some() && !under.as_ref().is_some_and(|t| t.1 == ItemKind::Spacer)
                {
                    cursor = IDC_HAND
                }
                self.hover_item(
                    s,
                    under
                        .map(|t| t.0)
                        .filter(|_| !leave && !menu)
                        .or_else(|| utility.map(dock::instrument_id)),
                )?;
                if let Some(part) = utility_click {
                    self.open_instrument(s, part)?
                }
                if right {
                    match over {
                        Some(n) => self.show_popup(n)?,
                        // The Dock itself: its margins and its clock.
                        None => self.show_surface_popup(x)?,
                    }
                }
                if up {
                    if let Some(d) = drag {
                        let id = held.unwrap_or_default();
                        let changed = match d.act {
                            dock::Act::Move => self.bar.pins.reorder(d.from, d.to),
                            dock::Act::Pin => self.pin_app(&id, d.to),
                            dock::Act::Remove => self.bar.pins.remove(&id),
                            dock::Act::Full | dock::Act::Stay => false,
                        };
                        if changed {
                            self.pin_changed()
                        }
                    } else if let Some(slot) = tool {
                        self.suite(slot)?
                    } else if let Some(n) = click {
                        match clicked {
                            Some((id, ItemKind::Shortcut | ItemKind::Widget)) => {
                                self.item_click(&id)?
                            }
                            Some((_, ItemKind::Spacer)) | None => {}
                            Some(_) => self.dock_app(
                                n,
                                if unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0 {
                                    Action::New
                                } else {
                                    Action::Primary
                                },
                            )?,
                        }
                    }
                }
            }
            Role::Search => {
                let (x, y) = (x - self.bar.inset(), y - 20.);
                dirty |= self.bar.point((!leave).then_some((x, y)));
                if right {
                    self.bar.dismiss_menu()
                }
                let hit = if leave { None } else { self.bar.hit(x, y) };
                cursor = match hit {
                    _ if self.bar.resizing.is_some() || hit == Some(Hit::Divider) => IDC_SIZEWE,
                    Some(Hit::Input) => IDC_IBEAM,
                    // What is only read, and the bar at its side.
                    Some(Hit::Look(on)) if !on.is_button() => IDC_ARROW,
                    Some(_) => IDC_HAND,
                    None => IDC_ARROW,
                };
                dirty |= self.bar.hover.target != hit;
                self.search.dirty |= dirty;
                self.bar.hover.target = hit;
                if let Some(m) = &mut self.bar.menu {
                    m.hover = if let Some(Hit::Menu(k)) = hit {
                        m.selected = k;
                        Some(k)
                    } else {
                        None
                    };
                    if down && hit.is_none() {
                        self.bar.dismiss_menu()
                    }
                }
                if down && hit == Some(Hit::Divider) {
                    self.bar.resizing = Some(self.bar.prefs.preview_width);
                }
                if self.bar.resizing.is_some() && (id == WM_MOUSEMOVE || up) {
                    let width = (self.bar.width() - x).round().clamp(360., 490.) as u16;
                    self.search.dirty = true;
                    if up {
                        self.bar.resizing = None;
                        self.bar.pressed = None;
                        if width != self.bar.prefs.preview_width {
                            self.patch_settings(serde_json::json!({"preview_width":width}))?;
                        }
                    } else {
                        self.bar.resizing = Some(width);
                    }
                }
                if down {
                    self.bar.press_at = (x, y);
                    self.bar.pressed = hit;
                    if hit == Some(Hit::Input) {
                        self.bar.click_input(
                            &self.renderer,
                            x,
                            unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0,
                        );
                    }
                    if hit == Some(launcher::look::THUMB) {
                        self.bar.look_pull(y, true)
                    }
                } else if id == WM_MOUSEMOVE && self.bar.pressed == Some(launcher::look::THUMB) {
                    self.bar.look_pull(y, false);
                    self.search.dirty = true
                } else if id == WM_MOUSEMOVE && self.bar.pressed == Some(Hit::Input) {
                    self.bar.click_input(&self.renderer, x, true);
                    self.search.dirty = true;
                } else if id == WM_MOUSEMOVE {
                    // Past a few pixels a held card is a drag, and the click
                    // is off.
                    if let Some(i) = self.bar.lifted(x, y) {
                        return self.drag_card(i);
                    }
                }
                if right
                    && self.bar.pinning.is_none()
                    && matches!(hit, Some(Hit::Row(_) | Hit::Toggle(_) | Hit::Answer))
                {
                    self.bar.aliasing = false;
                    self.bar.argument = None;
                    if let Some(Hit::Row(k) | Hit::Toggle(k)) = hit {
                        self.bar.select(k)
                    }
                    self.bar.show_menu(Some((x, y)));
                }
                if up {
                    if let Some(k) = self.bar.pressed.take().filter(|k| Some(*k) == hit) {
                        self.bar_click(k)?
                    }
                }
            }
            Role::Menu => {
                let Some(m) = &mut self.popup else {
                    self.card_pointer((!leave).then_some((x, y)));
                    if down || up {
                        self.card_click((x, y), down)?
                    }
                    return Ok(());
                };
                let previous = m.hover;
                m.hover = if leave { None } else { m.hit(x, y) };
                self.menu.dirty |= dirty || m.hover != previous;
                if let Some(k) = m.hover {
                    cursor = IDC_HAND;
                    m.selected = k
                }
                if down {
                    m.pressed = m.hover
                }
                if up && m.pressed.take().is_some_and(|k| Some(k) == m.hover) {
                    self.popup_action()?
                }
            }
            Role::Side => {
                if self.side_mouse(id, x, y)? {
                    cursor = IDC_HAND
                }
            }
        }
        if !leave {
            unsafe {
                let _ = SetCursor(Some(LoadCursorW(None, cursor)?));
            }
        }
        Ok(())
    }
    /// A press on one of the Dock's instruments: the card about it.
    pub fn open_instrument(&mut self, s: usize, kind: WidgetKind) -> Result<()> {
        self.items.detail_at = None;
        if kind == WidgetKind::Weather {
            self.refresh_weather(true)
        }
        self.show_card(s, &dock::instrument_id(kind))
    }
    /// A file is being dragged over display `s`'s Dock, or has left it.
    /// `what` is 0 for gone, 1 for a place among the pins, 2 for the bin, and
    /// one of the refusals of `drop_target` otherwise.
    fn drag_over(&mut self, s: usize, what: usize, x: isize) {
        let bin = self
            .bar
            .pins
            .position(shortcuts::RECYCLE_BIN)
            .map(|i| self.screens[s].dock().suite_count() + i);
        let Some((surface, dock)) = &mut self.screens[s].dock else {
            return;
        };
        let x = (x as i32 - surface.bounds.left) as f32 / surface.scale;
        dock.drop_x = (what == 1).then_some(x);
        dock.refused = match what {
            drop_target::NOT_FILES => Some((x, dock::FILES_ONLY)),
            drop_target::NOT_BIN => Some((x, dock::BIN_REFUSES)),
            drop_target::NO_ROOM => Some((x, dock::FULL)),
            _ => None,
        };
        dock.drop_on = bin.filter(|_| what == 2);
        surface.dirty = true
    }
    /// Dispatch a global shortcut action (from `WM_HOTKEY` or modifier-only chord).
    pub fn trigger_hotkey_action(&mut self, action: HotkeyAction) -> Result<()> {
        self.dismiss_popup();
        if action != HotkeyAction::Reach {
            // What it is for is the window the keyboard came from.
            self.keys_leave(true)
        }
        if matches!(
            action,
            HotkeyAction::CaptureRegion
                | HotkeyAction::CaptureScreen
                | HotkeyAction::CaptureOcr
                | HotkeyAction::Circle
                | HotkeyAction::RecordRegion
                | HotkeyAction::RecordScreen
        ) {
            self.cue(voice::tts::Cue::Capture);
        }
        match action {
            HotkeyAction::CaptureRegion => self.capture(0)?,
            HotkeyAction::CaptureScreen => self.capture(1)?,
            HotkeyAction::CaptureOcr => self.capture(2)?,
            HotkeyAction::Circle => self.capture(4)?,
            HotkeyAction::Reach => {
                capture::overlay::cancel();
                self.reach()?
            }
            HotkeyAction::RecordRegion => {
                if self.recorder.is_active() {
                    self.stop_recording(true);
                } else {
                    self.capture(3)?;
                }
            }
            HotkeyAction::RecordScreen => self.record_screen()?,
            HotkeyAction::Shelf => {
                capture::overlay::cancel();
                if self.visible {
                    self.close(false, false)?;
                }
                self.toggle_shelf();
            }
            HotkeyAction::Dictate => {
                let vk = self
                    .hotkeys
                    .shortcut(HotkeyAction::Dictate)
                    .map_or(b'D' as u16, |s| s.vk);
                self.toggle_voice_hotkey(voice::pipeline::Mode::Dictate, vk);
            }
            // What Ask is doing ends before it listens again.
            HotkeyAction::Ask if self.deed_key() => {}
            HotkeyAction::Ask => {
                let vk = self
                    .hotkeys
                    .shortcut(HotkeyAction::Ask)
                    .map_or(b'A' as u16, |s| s.vk);
                self.toggle_voice_hotkey(voice::pipeline::Mode::Ask { web_search: false }, vk);
            }
            HotkeyAction::Edit => {
                let vk = self
                    .hotkeys
                    .shortcut(HotkeyAction::Edit)
                    .map_or(b'E' as u16, |s| s.vk);
                self.toggle_voice_hotkey(voice::pipeline::Mode::Edit, vk);
            }
            HotkeyAction::Search => {
                capture::overlay::cancel();
                if !self.visible && self.bar.prefs.search_screen == Screens::Active {
                    let order = self.connected();
                    let rects: Vec<_> = order.iter().map(|&i| self.screens[i].rect).collect();
                    self.search_on = screens::pointer(&rects).map(|i| order[i]);
                }
                if self.visible {
                    self.close(true, false)?
                } else {
                    self.open(false)?
                }
            }
        }
        Ok(())
    }

    fn handle_chord_event(&mut self, ev: chord::ChordEvent) -> Result<()> {
        use chord::ChordEvent::*;
        match ev {
            CapturePreview(sc) => {
                if let Some(action) = self.capturing_hotkey {
                    self.ui.send(serde_json::json!({
                        "hotkey_capture": {
                            "action": action.key_name(),
                            "keys": sc.format_partial(),
                            "done": false,
                            "cancelled": false,
                            "error": null
                        }
                    }));
                }
            }
            CaptureCancelled => {
                if let Some(action) = self.capturing_hotkey.take() {
                    self.sync_chord_hook();
                    self.ui.send(serde_json::json!({
                        "hotkey_capture": {
                            "action": action.key_name(),
                            "keys": "",
                            "done": false,
                            "cancelled": true,
                            "error": null
                        }
                    }));
                }
            }
            CaptureDone(sc) => {
                if let Some(action) = self.capturing_hotkey.take() {
                    let preview = sc.format_partial();
                    if !sc.is_valid() {
                        self.sync_chord_hook();
                        self.ui.send(serde_json::json!({
                            "hotkey_capture": {
                                "action": action.key_name(),
                                "keys": preview,
                                "done": true,
                                "cancelled": false,
                                "error": "Use a modifier + key, or 2+ modifiers (e.g. Ctrl+Win)"
                            }
                        }));
                    } else if let Some(other) = self.bar.prefs.hotkeys.find_duplicate(action, sc) {
                        self.sync_chord_hook();
                        self.ui.send(serde_json::json!({
                            "hotkey_capture": {
                                "action": action.key_name(),
                                "keys": sc.to_string(),
                                "done": true,
                                "cancelled": false,
                                "error": format!("Already used by {}", other.label())
                            }
                        }));
                    } else {
                        let canonical = sc.to_string();
                        self.bar.prefs.hotkeys.set(action, canonical.clone());
                        self.bar.persist();
                        self.rebind_hotkeys();
                        self.ui.send(serde_json::json!({
                            "hotkey_capture": {
                                "action": action.key_name(),
                                "keys": canonical,
                                "done": true,
                                "cancelled": false,
                                "error": null
                            }
                        }));
                    }
                }
            }
            Down(action) => match action {
                HotkeyAction::Edit => {
                    self.keys_leave(true);
                    self.voice_chord_down(HotkeyAction::Edit, voice::pipeline::Mode::Edit)
                }
                HotkeyAction::Dictate => {
                    self.keys_leave(true);
                    self.voice_chord_down(HotkeyAction::Dictate, voice::pipeline::Mode::Dictate);
                }
                HotkeyAction::Ask if self.deed_key() => {}
                HotkeyAction::Ask => {
                    self.keys_leave(true);
                    self.voice_chord_down(
                        HotkeyAction::Ask,
                        voice::pipeline::Mode::Ask { web_search: false },
                    );
                }
                other => {
                    self.pending_action_chord = Some(other);
                }
            },
            Up(action) => match action {
                HotkeyAction::Dictate | HotkeyAction::Ask | HotkeyAction::Edit => {
                    self.voice_chord_up(action)
                }
                other if self.pending_action_chord == Some(other) => {
                    self.pending_action_chord = None;
                    self.trigger_hotkey_action(other)?;
                }
                _ => {}
            },
            Abort(action) => {
                if self.pending_action_chord == Some(action) {
                    self.pending_action_chord = None;
                }
                if matches!(
                    action,
                    HotkeyAction::Dictate | HotkeyAction::Ask | HotkeyAction::Edit
                ) {
                    self.voice_chord_abort(action);
                }
            }
        }
        Ok(())
    }

    pub fn events(&mut self) -> AnyResult<()> {
        unsafe {
            // Search is never unplugged: it carries what must outlive any
            // one display's windows.
            let anchor = self.search.hwnd();
            let shell = RegisterWindowMessageW(windows::core::w!("SHELLHOOK"));
            let _ = RegisterShellHookWindow(anchor);
            let mut tray = Tray::new(anchor, &self.hotkey)?;
            self.tray_dirty = false;
            let timer = Process(CreateWaitableTimerExW(
                None,
                None,
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )?);
            self.media.start();
            edges::watch_pointer(anchor)?;
            self.cover = fullscreen::Watch::new();
            self.cover_soon();
            let (_seen, seen) = seen::Watch::new(anchor);
            self.seen = seen;
            self.sync_windows_taskbar();
            self.sync_handover();
            self.look_after_folders();
            let mut trouble = Trouble::default();
            loop {
                let began = now();
                let Err(e) = self.pump(shell, &mut tray, timer.0) else {
                    return Ok(());
                };
                let Some(wait) = trouble.met(now() - began, self.seen.hidden()) else {
                    return Err(e);
                };
                eprintln!("Sable goes on after: {e}");
                std::thread::sleep(Duration::from_secs_f64(wait));
                // All of it is laid out and drawn again.
                self.reflow_at = Some(now())
            }
        }
    }
    /// The loop itself, until Sable is to close. An error is one that ended
    /// a pass: Windows refuses to place or show a picture for a moment while
    /// the displays change, the session is taken over or a driver starts
    /// again, and says so to whoever draws just then.
    fn pump(&mut self, shell: u32, tray: &mut Tray, timer: HANDLE) -> AnyResult<()> {
        unsafe {
            let mut last = now();
            let mut high = None;
            let mut next_clock = now() + native::next_minute();
            let mut prepare_search = true;
            let mut told = false;
            loop {
                let mut windows_changed = false;
                let mut mouse_told = false;
                let began = now();
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let role = self.role(msg.hwnd);
                    // The handlers speak of the display the message is for.
                    match role {
                        Some(Role::Dock(s)) => self.dock_at = s,
                        Some(Role::Notch(s)) => self.notch_at = s,
                        _ => {}
                    }
                    // A cap that names a key goes down with it.
                    let pressed = matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN);
                    if (pressed || matches!(msg.message, WM_KEYUP | WM_SYSKEYUP))
                        && (self.visible || self.popup.is_some())
                        && launcher::keys::note(msg.wParam.0 as u16, pressed)
                    {
                        self.search.dirty |= self.visible;
                        self.menu.dirty |= self.popup.is_some()
                    }
                    match msg.message {
                        native::CLOCK_CHANGED => {
                            next_clock = 0.;
                            self.desk.clock_changed()
                        }
                        native::TASKBAR_CREATED if native::explorer_restarted() => {
                            tray.renew();
                            self.sync_windows_taskbar();
                            self.desk_restarted()
                        }
                        SEEN_CHANGED => {
                            for change in native::told() {
                                self.seen_changed(change)
                            }
                        }
                        file_manager::KEPT => windows_changed = true,
                        file_manager::FOLDERS => self.folders_changed(),
                        files::page::NEWS => self.file_page_news(),
                        m if m == shell && shell != 0 => {
                            let code = msg.wParam.0 as u32 & 0x7fff;
                            let window = matches!(
                                code,
                                HSHELL_WINDOWCREATED
                                    | HSHELL_WINDOWDESTROYED
                                    | HSHELL_WINDOWACTIVATED
                            );
                            if window && !self.owns(msg.lParam.0) {
                                windows_changed = true
                            }
                            // A window whose taskbar button flashes is told
                            // of here too, and again when it stops.
                            if code == HSHELL_REDRAW {
                                let flash = msg.wParam.0 as u32 & HSHELL_HIGHBIT != 0;
                                if self.items.ask(msg.lParam.0 as usize, flash) {
                                    self.sync_icons(false)
                                }
                            }
                            if code == HSHELL_WINDOWCREATED {
                                self.handover.appeared(msg.lParam.0)
                            }
                            // A window arriving, leaving, coming forward or
                            // changing display can change what covers one.
                            if window || code == HSHELL_MONITORCHANGED {
                                self.cover_soon()
                            }
                            if code == HSHELL_WINDOWACTIVATED {
                                self.focus_moved()?
                            }
                        }
                        WM_QUIT => return Ok(()),
                        WEB_MESSAGE => self.settings_messages()?,
                        agents::CHANGED => self.refresh_agents(),
                        agents::DISPATCHED => self.dispatched(),
                        EDITOR_EVENT => self.editor_messages()?,
                        RECORD_EVENT => self.record_messages(),
                        RESCAN => self.scan(),
                        ICON_READY => {
                            self.sync_icons(false);
                            self.sync_tray_icons();
                            self.sync_hub()
                        }
                        FILES_READY => self.receive_files(),
                        OPEN_FAILED => self.launch_notice(OpenFailure::message(msg.wParam.0)),
                        WINDOWS_PROMPT => self.windows_prompt(msg.lParam.0, msg.wParam.0),
                        BIN_CHANGED => self.bin_changed(),
                        UPDATE_READY => self.update_ready(),
                        media::READY => self.media_ready(),
                        VOLUME_CHANGED => self.volume_changed(),
                        COVER_CHANGED if msg.wParam.0 == widgets::desk::MOVED => self.desk_covers(),
                        COVER_CHANGED => {
                            if msg.wParam.0 == fullscreen::FRONT {
                                if let Some(cover) = &mut self.cover {
                                    cover.follow(GetForegroundWindow())
                                }
                                self.desk_covers();
                                self.focus_moved()?
                            }
                            self.cover_soon()
                        }
                        WM_MOUSEMOVE | LEAVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEWHEEL
                            if self.switcher.owns(msg.hwnd) =>
                        {
                            self.switch_mouse(&msg)
                        }
                        WM_MOUSEMOVE | LEAVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEWHEEL
                            if self.previews.owns(msg.hwnd) =>
                        {
                            self.preview_mouse(&msg)?
                        }
                        WM_MOUSEMOVE | LEAVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP
                            if self.desk.owns(msg.hwnd) =>
                        {
                            self.desk_mouse(&msg)?
                        }
                        WM_INPUT => {
                            mouse_told = true;
                            if let Some(s) = self.listener() {
                                let surface = self.screens[s].notch_surface();
                                if (self.screens[s].island().live_preview.is_some()
                                    || self.screens[s].island().agents.approval.is_some())
                                    && WindowFromPoint(msg.pt) == surface.hwnd()
                                {
                                    if let Some(delta) = edges::raw_wheel(msg.lParam) {
                                        self.preview_scroll(s, delta, true, msg.time);
                                    }
                                }
                            }
                            DispatchMessageW(&msg);
                        }
                        WM_HOTKEY if msg.wParam.0 == voice_host::WRITE_ESCAPE as usize => {
                            if self.edit_review.is_some() {
                                self.decide_edit(voice::pipeline::EditChoice::Cancel)
                            } else {
                                self.decide_write(false)
                            }
                        }
                        WM_HOTKEY if msg.wParam.0 == steps::ESCAPE as usize => self.deed_escaped(),
                        WM_HOTKEY => {
                            let action =
                                HotkeyAction::from_id(msg.wParam.0).unwrap_or(HotkeyAction::Search);
                            self.trigger_hotkey_action(action)?;
                        }
                        CHORD_EVENT => {
                            if let Some(ev) =
                                chord::SwitchEvent::decode(msg.wParam.0, msg.lParam.0 as usize)
                            {
                                self.switch_event(ev)
                            } else if let Some(ev) =
                                chord::ChordEvent::decode(msg.wParam.0, msg.lParam.0 as usize)
                            {
                                self.handle_chord_event(ev)?;
                            }
                        }
                        // These wake the loop. What they announce is taken
                        // below, once a pass, so none is lost to a drag.
                        ARTIFACT_READY
                        | CAPTURE_EVENT
                        | VOICE_EVENT
                        | looking::FOUND
                        | steps::files::CHANGED => {}
                        // The same for a worker that is done: see `collect`.
                        SETTINGS_READY
                        | CONTROL_READY
                        | CATALOG_READY
                        | HARDWARE_READY
                        | HARDWARE_DONE
                        | BIN_READY
                        | SYSTEM_READY
                        | WEATHER_READY
                        | notification_area::READY => {}
                        SHELF_OVER => {
                            if let Some(Role::Notch(s)) = role {
                                self.shelf_over(s, msg.wParam.0 == 1)
                            }
                        }
                        SHELF_DROP => {
                            if let (Some(Role::Notch(s)), Some(files)) =
                                (role, drop_target::take_shelf())
                            {
                                self.shelf_drop(s, files)
                            }
                        }
                        TRAY if msg.lParam.0 as u32 == WM_RBUTTONUP
                            || msg.lParam.0 as u32 == WM_LBUTTONUP =>
                        {
                            match tray.menu()? {
                                1 => self.open(false)?,
                                n @ (2..=4 | 9) => {
                                    // The shared look. A surface with its
                                    // own override keeps it.
                                    self.bar.prefs.material = match n {
                                        2 => Material::PureObsidian,
                                        3 => Material::Graphite,
                                        4 => Material::LiquidGlass,
                                        _ => Material::PitchObsidian,
                                    };
                                    self.bar.persist();
                                    self.ui.dirty = true;
                                    self.layout()?
                                }
                                7 => self.voice(avatar::Mood::Listening),
                                n @ 5..=8 => self.island_state(island::STATES[n as usize - 5]),
                                10 => return Ok(()),
                                11 => self.show_settings()?,
                                12 => self.voice(avatar::Mood::Idle),
                                13 => self.voice(avatar::Mood::Thinking),
                                _ => {}
                            }
                        }
                        LOST if role == Some(Role::Search)
                            && self.visible
                            && GetForegroundWindow() != self.search.hwnd() =>
                        {
                            self.close(false, false)?
                        }
                        LOST if role == Some(Role::Menu)
                            && GetForegroundWindow() != self.menu.hwnd() =>
                        {
                            self.dismiss_popup()
                        }
                        LOST if role.is_some() => self.keys_lost(msg.hwnd),
                        access::ASK => self.answer_access(msg.hwnd)?,
                        CANCEL_CAPTURE if GetCapture() != msg.hwnd => match role {
                            Some(Role::Notch(s)) => {
                                let (surface, island) = self.screens[s].notch.as_mut().unwrap();
                                island.level = None;
                                surface.dirty |= island.pressed.take().is_some();
                                self.bar.shelf.held = None
                            }
                            Some(Role::Dock(s)) => {
                                let (surface, dock) = self.screens[s].dock.as_mut().unwrap();
                                if dock.down.is_some() {
                                    dock.cancel();
                                    surface.dirty = true
                                }
                            }
                            Some(Role::Search) => {
                                self.bar.resizing = None;
                                self.search.dirty |= self.bar.pressed.take().is_some()
                            }
                            Some(Role::Menu) => {
                                if let Some(m) = &mut self.popup {
                                    m.pressed = None
                                }
                            }
                            Some(Role::Side) => {
                                self.side_notch.pressed = None;
                                self.side_notch.drag = None;
                                self.side.dirty = true
                            }
                            None => self.desk_released(msg.hwnd)?,
                        },
                        WM_DROPFILES if matches!(role, Some(Role::Dock(_))) => {
                            self.drop_files(drop_target::legacy(msg.wParam))
                        }
                        PIN_DROP if matches!(role, Some(Role::Dock(_))) => {
                            if msg.wParam.0 == drop_target::BIN {
                                if let Some(paths) = drop_target::take_bin() {
                                    self.recycle(paths)
                                }
                            } else if let Some(files) = drop_target::take() {
                                self.drop_files(files)
                            }
                        }
                        PIN_OVER => {
                            if let Some(Role::Dock(s)) = role {
                                self.drag_over(s, msg.wParam.0, msg.lParam.0)
                            }
                        }
                        // One change of the displays reports many times. It
                        // is laid out once, when the reports have stopped.
                        REFLOW => self.reflow_at = Some(now() + REFLOW_WAIT),
                        WM_MOUSEMOVE | LEAVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN
                        | WM_RBUTTONUP | WM_MOUSEWHEEL | WM_MOUSEHWHEEL
                            if role.is_some() =>
                        {
                            self.mouse(role.unwrap(), &msg)?
                        }
                        // Enter held down is one press, and so is Space in a
                        // menu. What a menu asks to confirm waits for the key
                        // to come up first.
                        WM_KEYDOWN
                            if (msg.wParam.0 == VK_RETURN.0 as usize
                                || msg.wParam.0 == VK_SPACE.0 as usize
                                    && role == Some(Role::Menu))
                                && msg.lParam.0 & (1 << 30) != 0
                                && (role == Some(Role::Menu)
                                    || self.visible
                                        && self.bar.menu.is_some()
                                        && (role.is_some() || msg.hwnd.is_invalid())) => {}
                        WM_KEYDOWN if role == Some(Role::Menu) => {
                            self.popup_key(VIRTUAL_KEY(msg.wParam.0 as u16))?
                        }
                        // F10 comes as a system key. With Shift it is the
                        // menu key, on the surfaces that take keys.
                        WM_KEYDOWN | WM_SYSKEYDOWN
                            if matches!(
                                role,
                                Some(Role::Dock(_) | Role::Notch(_) | Role::Side)
                            ) && (msg.message == WM_KEYDOWN
                                || msg.wParam.0 == VK_F10.0 as usize) =>
                        {
                            let down = |key: VIRTUAL_KEY| GetKeyState(key.0 as i32) < 0;
                            self.keys_key(
                                VIRTUAL_KEY(msg.wParam.0 as u16),
                                down(VK_CONTROL),
                                down(VK_SHIFT),
                                msg.lParam.0 & (1 << 30) != 0,
                            )?;
                            if self.side_typing() {
                                let _ = TranslateMessage(&msg);
                            }
                        }
                        WM_CHAR if role == Some(Role::Side) => self.side_char(msg.wParam.0 as u16),
                        // A key for a window that is not the shell's own,
                        // the capture overlay or a pinned capture, goes to
                        // that window below.
                        WM_KEYDOWN if self.visible && (role.is_some() || msg.hwnd.is_invalid()) => {
                            let key = msg.wParam.0 as u16;
                            if !self.search_key(key, msg.lParam.0 & (1 << 30) != 0)? {
                                continue;
                            }
                            if !(0x30..=0x35).contains(&key)
                                || GetKeyState(VK_CONTROL.0 as i32) >= 0
                                || GetKeyState(VK_MENU.0 as i32) < 0
                                || GetKeyState(VK_SHIFT.0 as i32) < 0
                            {
                                let _ = TranslateMessage(&msg);
                            }
                        }
                        WM_CHAR if self.visible && (role.is_some() || msg.hwnd.is_invalid()) => {
                            let u = msg.wParam.0 as u16;
                            if (0xd800..=0xdbff).contains(&u) {
                                high = Some(u);
                                continue;
                            }
                            let ch = char::decode_utf16(high.take().into_iter().chain([u]))
                                .next()
                                .and_then(|c| c.ok());
                            if let Some(ch) = ch.filter(|c| !c.is_control()) {
                                if let Some(a) = &mut self.bar.argument {
                                    if a.len() < 512 {
                                        a.push(ch)
                                    }
                                } else {
                                    self.bar.edit(Some(ch), false)
                                }
                                self.search.dirty = true;
                            }
                        }
                        _ => {
                            let _ = TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                        }
                    }
                }
                // Once for each: what is said again can itself take long.
                told = !told && now() - began > MODAL;
                if told {
                    native::say_again()
                }
                if windows_changed {
                    self.refresh_windows()
                }
                if now() >= next_clock {
                    next_clock = now() + native::next_minute();
                    tray.keep();
                    self.check_state();
                    self.scheduled_updates();
                    self.scheduled_dictations();
                    // A taskbar Explorer brought back unseen goes away again.
                    self.keep_windows_taskbar();
                    let clock = native::time_formatted(self.bar.prefs.clock_format);
                    let date = native::short_date();
                    let mut dock_time_changed = clock != self.clock;
                    let old = std::mem::replace(&mut self.clock, clock);
                    for screen in &mut self.screens {
                        if let Some((_, dock)) = &mut screen.dock {
                            if dock_time_changed {
                                dock.turn_from(&old)
                            }
                            if dock.short_date != date {
                                dock.short_date.clone_from(&date);
                                dock_time_changed = true;
                            }
                        }
                    }
                    self.refresh_weather(false);
                    self.sync_errand();
                    self.ui.dirty = true;
                    self.refresh_windows();
                    self.read_settings();
                    if self.bar.prefs.show_clock && dock_time_changed {
                        self.mark_docks()
                    }
                }
                let t = now();
                self.due(t)?;
                if self.tray_dirty {
                    self.tray_dirty = false;
                    tray.set_tip(&self.hotkey);
                }
                if tray.shown {
                    for (what, file) in self.lost.drain(..) {
                        let file = file.display();
                        tray.reminder(
                            "Sable",
                            &format!("{what} couldn’t be read. Your old file is kept at {file}"),
                        )
                    }
                }
                let note_timeout = self
                    .notebook
                    .tick(tray, &mut self.ui.dirty)
                    .min(self.sync_countdown())
                    .min(self.sync_recording());
                if std::mem::take(&mut self.notebook.rang) {
                    self.announce("Timer finished", false);
                    // Sable's own sound, or the Windows one where that is
                    // switched off or turned all the way down. Never both.
                    let p = &self.bar.prefs;
                    if self.bar.writable && p.cue_timer && p.sound_volume > 0 {
                        self.cue(voice::tts::Cue::TimerDone)
                    } else {
                        let _ = windows::Win32::System::Diagnostics::Debug::MessageBeep(
                            MB_ICONEXCLAMATION,
                        );
                    }
                }
                let cockpit = self.step(t, last)?;
                last = t;
                let next = now();
                // A live meter is functional feedback even when the user turns
                // off motion. Match its audio packet cadence in that mode.
                let frame = self.next_frame(t, next);
                // At the first idle opportunity, warm the Search drawing
                // resources without presenting a window or delaying a frame.
                if prepare_search {
                    if self.visible || self.closing {
                        prepare_search = false;
                    } else if frame.is_none() {
                        prepare_search = false;
                        self.rest(SEARCH)?;
                        continue; // Recheck input and deadlines before sleeping.
                    }
                }
                if self.trim_at.is_some_and(|t| t <= next) {
                    self.trim_idle()
                }
                let clock_deadline = self.trim_at.map_or(next_clock, |t| t.min(next_clock)) - next;
                let timeout = self.patience(next, clock_deadline.min(note_timeout), cockpit);
                // The wheel over live text comes this way too, and is not
                // kept waiting.
                if mouse_told && self.listener().is_none() {
                    wait_gathering(frame, Some(timeout), timer, frame_interval(false))?
                } else {
                    wait(frame, Some(timeout), timer)?
                }
            }
        }
    }
    /// Work that waits for a burst of reports to end. Each of these is a
    /// time to wake at, set by an event and cleared when it runs: nothing
    /// here repeats.
    pub fn due(&mut self, t: f64) -> AnyResult<()> {
        if self.bar.owed.take() && self.unread_at.is_none() {
            self.check_state()
        }
        if self.unread_at.is_some_and(|at| at <= t) {
            self.ask_again(t)?
        }
        self.collect();
        // Asked for, and the message is gone: see `native::say_again`.
        if self.reflow_at.is_none() && native::reflow_owed() {
            self.reflow_at = Some(t + REFLOW_WAIT)
        }
        if self.reflow_at.is_some_and(|at| at <= t) {
            self.reflow_at = None;
            native::reflowed();
            // The compositor refused once, perhaps as a driver started
            // again. It is asked anew, not written off until the next start.
            self.glass_failed = false;
            self.layout()?;
            self.sync_agents();
            self.ui.dirty = true;
            self.cover_soon()
        }
        for slot in 0..self.cover_at.len() {
            if self.cover_at[slot].is_some_and(|at| at <= t) {
                self.cover_at[slot] = None;
                self.check_covers()?
            }
        }
        self.show_due_detail(t)?;
        if self.items.bin_at.is_some_and(|at| at <= t) {
            self.count_bin()
        }
        self.agent_clock();
        self.feed_hub_widgets(t);
        self.hover_tick(t);
        self.shelf_tick(t)?;
        self.voice_tick(t);
        self.deed_tick(t);
        self.record_messages();
        self.editor_messages()?;
        if let Some(s) = self.listener().filter(|_| self.reduce) {
            let secs = if self.screens[s].island().recording {
                self.recorder.elapsed() as u32
            } else {
                (t - self.voice_start) as u32
            };
            if secs != self.screens[s].island().elapsed as u32 {
                self.screens[s].notch_surface_mut().dirty = true
            }
        }
        Ok(())
    }
    /// Move everything on by one pass and paint what is owed. `last` is when
    /// the pass before this one began. Returns the seconds until the Hardware
    /// page next needs the loop.
    pub fn step(&mut self, t: f64, last: f64) -> AnyResult<Option<f64>> {
        if self.ui.visible() && self.ui.ready && self.ui.dirty {
            self.paint_settings()?
        }
        self.switch_tick(t);
        self.preview_tick(t, ((t - last) as f32).min(0.05))?;
        let cockpit = self.cockpit_tick(t);
        if self.breathes() {
            self.bar.blink += (t - last) as f32;
            if self.bar.blink > 1.5 {
                self.bar.blink = 0.5 + (self.bar.blink - 0.5) % 1.;
                // All of it is drawn again once in each breath, so an age it
                // tells in words does not stand still.
                self.search.dirty = true
            }
            // It takes its own steps, however often the loop wakes. Handing
            // glass a place wakes it too, and a step for each would never
            // let it rest.
            if t >= self.caret_at {
                self.caret = self.bar.blink >= 0.5;
                self.caret_at = t + self.bar.caret_wait(&self.renderer)
            }
        }
        // A step the Side Notch may not take is one it never owed. Where it
        // can be seen, a countdown still turns.
        if self.side_holds() && (self.seen.hidden() || !self.side_notch.counting()) {
            self.side_painted = t
        }
        self.side_tick(t);
        self.desk_tick(t)?;
        self.read_instruments(t);
        // The Side Notch counts its own steps. When the other lights take
        // one, it takes its next with them rather than wake the loop again.
        if self.next_step(t).is_some_and(|wait| wait < 0.0001)
            && self.side_light(t).is_some_and(|wait| wait < TOGETHER)
        {
            self.side.dirty = true
        }
        self.access_pass(t)?;
        self.tick(((t - last) as f32).min(0.05))?;
        self.deed_read();
        Ok(cockpit)
    }
    /// A Notch, a Dock or the Side Notch holds its picture when all it owes
    /// is more of what never ends, and nobody can see that, or energy saver
    /// or a remote session asks for quiet. News is still drawn, as is a
    /// voice session, and motion the user began runs to its end where it
    /// can be seen. The lights go on from where they stood.
    pub fn notch_holds(&self, s: &Screen) -> bool {
        s.notch.as_ref().is_some_and(|(surface, island)| {
            let lights = island.ambient || island.ambient_ear_only;
            surface.motion
                && !surface.dirty
                && island.state != State::Active
                && (self.seen.hidden() || self.seen.sparing() && lights)
        })
    }
    pub fn dock_holds(&self, s: &Screen) -> bool {
        s.dock.as_ref().is_some_and(|(surface, dock)| {
            surface.motion
                && !surface.dirty
                && !s.edges.dock_moved
                && (self.seen.hidden() || self.seen.sparing() && dock.ambient_badge_only)
        })
    }
    fn side_holds(&self) -> bool {
        !self.side.motion
            && !self.side.dirty
            && (self.seen.hidden() || self.seen.sparing() && self.side_notch.pulsing())
    }
    /// Windows said that the desktop can or cannot be seen now.
    pub fn seen_changed(&mut self, change: seen::Change) {
        let was = self.seen.hidden();
        self.seen.take(change);
        // Its countdown stood still.
        self.side.dirty |= was && !self.seen.hidden() && self.side.shown
    }
    /// The wait for the Side Notch's next step, while its lights move.
    fn side_light(&self, now: f64) -> Option<f64> {
        (self.side.shown && !self.reduce && self.side_notch.pulsing())
            .then(|| self.side_painted + 1. / self.bar.prefs.light_steps() - now)
    }
    /// How long the loop may sleep when no frame is due, at most `longest`.
    pub fn patience(&mut self, next: f64, longest: f64, cockpit: Option<f64>) -> f64 {
        let timeout = self.agent_timeout(longest);
        let timeout = if self.reduce
            && self.playing()
            && self.screens.iter().any(|s| {
                s.notch
                    .as_ref()
                    .is_some_and(|n| n.1.state == State::Expanded && n.1.tab == 0)
            }) {
            self.mark_notches();
            timeout.min(1.)
        } else {
            timeout
        };
        let timeout = if self.reduce && self.listener().is_some() {
            timeout.min(1.)
        } else {
            timeout
        };
        // Watch the pointer only while a preview is armed or up,
        // and the microphone only while its meter is on screen.
        let timeout = if self.previews.phase.active() || self.previews.open() {
            timeout.min(1. / 60.)
        } else {
            timeout
        };
        let timeout = if self.voice_hold.is_some() {
            timeout.min(1. / 30.)
        } else {
            timeout
        };
        let timeout = self.switcher.wait(next, timeout);
        let timeout = cockpit.map_or(timeout, |s| timeout.min(s));
        let timeout = self.deed_due().map_or(timeout, |s| timeout.min(s));
        let joined = self
            .next_step(next)
            .zip(self.side_light(next))
            .is_some_and(|(step, side)| step - side < TOGETHER);
        let timeout = if self.side_holds() {
            if self.side_notch.counting() && !self.seen.hidden() {
                timeout.min((self.side_painted + 1. - next).max(0.))
            } else {
                timeout
            }
        } else if joined {
            timeout
        } else {
            self.side_timeout(timeout, next)
        };
        // The waits set above, each for as long as it has left.
        [
            self.hover_open.map(|(_, deadline)| deadline),
            self.hover_panel.and_then(|(_, due)| due),
            self.reply_until,
            self.pending_voice_cue.map(|v| v.0),
            self.dictation_tap,
            self.reflow_at,
            self.apps_by.filter(|&at| next < at),
            self.items.bin_at,
            self.items.detail_at,
            self.items.leave_at,
            self.scene_at(),
            self.card_due(),
            self.desk.next(next, self.bar.prefs.light_steps()),
            self.instruments_due(),
            self.extras.next(),
            self.bar.shelf.notice_deadline(),
            self.side_open_at,
            self.side_close_at,
            self.access.look_at,
            self.bar.look_wakes(),
            self.unread_at,
        ]
        .into_iter()
        .chain(self.cover_at)
        .flatten()
        .fold(timeout, |wait, at| wait.min((at - next).max(0.)))
    }
}

/// The apartment a test makes its windows in.
#[cfg(test)]
pub struct Apartment;
#[cfg(test)]
impl Apartment {
    pub fn enter() -> Self {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() }
        Self
    }
}
#[cfg(test)]
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}
/// Hand the loop these messages of the shell's own, and then its end. How
/// long it took over them, in seconds.
#[cfg(test)]
pub fn hand_over(app: &mut App, messages: &[u32]) -> f64 {
    // A tray with no window has no icon.
    let mut tray = Tray::new(HWND::default(), "Alt+Space").unwrap();
    let began = now();
    unsafe {
        for &msg in messages {
            PostThreadMessageW(GetCurrentThreadId(), msg, WPARAM(0), LPARAM(0)).unwrap();
        }
        PostQuitMessage(0);
    }
    app.pump(0, &mut tray, HANDLE::default()).unwrap();
    now() - began
}
/// The message that a worker is done can come after its work was taken. The
/// next worker runs by then, and the loop does not stand still for it.
#[test]
fn a_late_message_waits_for_no_worker() {
    let _com = Apartment::enter();
    fn slow<T: Default + Send + 'static>() -> Option<live::Worker<T>> {
        Some(items::spawn(WM_NULL, || {
            std::thread::sleep(Duration::from_secs(2));
            T::default()
        }))
    }
    let mut app = App::new(false).unwrap();
    (app.settings, app.control, app.scan) = (slow(), slow(), slow());
    (app.hw_read, app.hw_act) = (slow(), slow());
    let took = hand_over(
        &mut app,
        &[
            SETTINGS_READY,
            CONTROL_READY,
            CATALOG_READY,
            HARDWARE_READY,
            HARDWARE_DONE,
        ],
    );
    assert!(took < 1., "{took}");
    assert!(app.settings.is_some() && app.control.is_some() && app.scan.is_some());
    assert!(app.hw_read.is_some() && app.hw_act.is_some());
    // Nor does a switch that has turned wait for a reading from before.
    app.control = Some(items::spawn(WM_NULL, || true));
    while !app.control.as_ref().unwrap().is_finished() {
        std::thread::sleep(Duration::from_millis(1))
    }
    let began = now();
    app.collect();
    assert!(now() - began < 1. && app.control.is_none());
}
/// One refused picture is no reason to close. The loop rests a moment and
/// draws everything again, and only trouble that stays ends it.
#[test]
fn a_refused_picture_does_not_end_the_shell() {
    let mut trouble = Trouble::default();
    // Now and then, for weeks.
    for _ in 0..500 {
        assert_eq!(trouble.met(60., false), Some(0.1));
    }
    // All night behind the lock screen, about once a second.
    for _ in 0..40_000 {
        let wait = trouble.met(0.01, true).unwrap();
        assert!((0.1..=1.).contains(&wait));
    }
    assert_eq!(trouble.met(0.01, true), Some(1.));
    // Every time, with the user looking on.
    let mut trouble = Trouble::default();
    let mut waited = 0.;
    while let Some(wait) = trouble.met(0.01, false) {
        waited += wait
    }
    assert!((15.0..40.).contains(&waited), "{waited}");
}
/// The icon is asked for again until Explorer takes it, and once more when
/// Explorer has started anew. None of it is an error.
#[test]
fn the_tray_icon_waits_for_explorer() {
    // Explorer takes no icon for a window that is not there.
    let mut tray = Tray::new(HWND::default(), "Alt+Space").expect("no icon is no error");
    tray.keep();
    tray.renew();
}
