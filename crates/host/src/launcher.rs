use platform_win::{
    discovery::{Application, Inventory},
    icons, settings, storage,
};
use render::*;
use std::sync::Arc;
pub const HEIGHT: f32 = 484.;
use crate::menu::{self, Action, Menu};
#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum Hit {
    Input,
    Esc,
    Row(usize),
    Toggle(usize),
    PreviewToggle,
    Button(Action),
    Tab,
    Actions,
    Preview,
    Enter,
    Menu(usize),
    Answer,
}
const FOOT: [(Hit, f32, f32); 4] = [
    (Hit::Tab, 0., 117.),
    (Hit::Actions, 117., 109.),
    (Hit::Preview, 226., 110.),
    (Hit::Enter, 336., 112.),
];
const BUTTONS: [(Action, f32, f32); 3] = [
    (Action::Primary, 24., 83.),
    (Action::New, 115., 128.),
    (Action::Pin, 251., 115.),
];

use search::{Answer, CatalogSnapshot, Entry, Kind, Search};
pub struct Launcher {
    pub prefs: Preferences,
    pub network: settings::Network,
    pub sections: Vec<&'static str>,
    pub cursor: usize,
    pub select_all: bool,
    pub blink: f32,
    pub scrollbar: f32,
    pub files: Option<crate::live::FileWorker>,
    live: bool,
    pub search: Search,
    pub query: String,
    pub answer: Option<Answer>,
    pub menu: Option<Menu>,
    pub exiting: Option<Menu>,
    pub hover: Hover<Hit>,
    pub pressed: Option<Hit>,
    pub selected_y: Spring,
    pub scroll: Spring,
    pub scroll_to: f32,
    knobs: [Spring; 11],
    pub pins: storage::Pins,
    pub writable: bool,
    pub argument: Option<String>,
    pub reveal: Spring,
    lens: Spring,
    icon_elapsed: f32,
    icon_focus: Option<usize>,
    pub status: String,
    pub states: settings::States,
    pub inventory: Inventory,
    pub preview: bool,
    pub aliasing: bool,
    pub icons: Option<icons::Cache>,
    /// The web search row was added under the results for this query,
    /// so Enter on it searches for the query itself.
    pub web_row: bool,
    /// The accent, as it reads on the Search surface.
    pub hue: u32,
    /// Search is picking an app or a folder for the Dock, and this is the
    /// slot the next one goes to. Only apps and folders are listed, Enter
    /// adds, and the bar stays open.
    pub pinning: Option<usize>,
    /// The Shelf: the store its rows come from, and the work behind it.
    pub shelf: crate::shelf::Shelf,
    /// The preview pane seating what it shows: 0 as a new row is chosen,
    /// 1 once its details stand in place.
    detail_in: Spring,
    /// The row the pane last showed, so a change of row is seen once.
    detail_of: Option<u32>,
}
/// The buttons under a capture in the preview pane. A text has no picture
/// to pin, so its two share the width.
fn artifact_buttons(kind: artifacts::Kind) -> &'static [(Action, &'static str, f32, f32)] {
    match kind {
        artifacts::Kind::Shot => &[
            (Action::Primary, "Open", 24., 72.),
            (Action::Annotate, "Annotate", 104., 96.),
            (Action::CopyItem, "Copy", 208., 76.),
            (Action::PinScreen, "Pin", 292., 74.),
        ],
        artifacts::Kind::Clip => &[
            (Action::Primary, "Open", 24., 105.),
            (Action::CopyItem, "Copy", 137., 110.),
            (Action::Location, "Reveal", 255., 111.),
        ],
        artifacts::Kind::Transcript | artifacts::Kind::Note => &[
            (Action::Primary, "Open", 24., 105.),
            (Action::CopyItem, "Copy", 137., 110.),
            (Action::SpeakItem, "Speak", 255., 111.),
        ],
        _ => &[
            (Action::Primary, "Open", 24., 167.),
            (Action::CopyItem, "Copy", 199., 167.),
        ],
    }
}
/// Break a text into at most `lines` lines of about `width` characters,
/// at spaces where there are any.
fn wrap(text: &str, width: usize, lines: usize) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for word in text.split_whitespace() {
        let full = out.len() == lines;
        match out.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word)
            }
            // No room for the rest: the last line says so.
            Some(line) if full => {
                line.push('…');
                break;
            }
            _ => out.push(word.chars().take(width).collect()),
        }
    }
    out
}
/// Reserve the same space for the mode chip when scrolling and painting the query.
const PIN_CHIP_WIDTH: f32 = 90.;
fn day() -> u32 {
    (std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        / 86400) as u32
}
impl Launcher {
    pub fn remember(&mut self) {
        if self.answer.is_none() {
            self.search.remember(&self.query, day());
            self.persist()
        }
    }
    pub fn new(live: bool) -> Self {
        let mut search = Search::new(if live {
            CatalogSnapshot::live(vec![])
        } else {
            CatalogSnapshot::synthetic()
        });
        search.query("");
        Self {
            prefs: Preferences::default(),
            network: Default::default(),
            sections: vec![],
            cursor: 0,
            select_all: false,
            blink: 0.,
            scrollbar: 0.,
            files: None,
            live,
            search,
            query: String::with_capacity(192),
            answer: None,
            menu: None,
            exiting: None,
            hover: Hover::default(),
            pressed: None,
            selected_y: Spring::new(92.),
            scroll: Spring::default(),
            scroll_to: 0.,
            knobs: [Spring::default(); 11],
            pins: storage::Pins::default(),
            writable: false,
            argument: None,
            reveal: Spring::new(1.),
            lens: Spring::default(),
            icon_elapsed: 1.,
            icon_focus: None,
            status: String::new(),
            states: settings::unknown(),
            inventory: Inventory::default(),
            preview: live,
            aliasing: false,
            icons: None,
            web_row: false,
            hue: VIOLET,
            pinning: None,
            shelf: Default::default(),
            detail_in: Spring::new(1.),
            detail_of: None,
        }
    }
    /// The artifact a result row stands for.
    pub fn artifact(&self, e: &Entry) -> Option<&artifacts::Artifact> {
        if !e.kind.artifact() {
            return None;
        }
        self.shelf.get(e.target.parse().ok()?)
    }
    /// Give Search a row for each capture, transcript and note in the
    /// store, newest first, after the rows it already has.
    pub fn index_artifacts(&mut self) {
        let Some(store) = &self.shelf.store else {
            return;
        };
        self.search.set_artifacts(
            store
                .rows()
                .filter_map(|a| Some((crate::shelf::row_kind(a.kind)?, &*a.title, a.id))),
        )
    }
    /// Open with the preview pane the way Settings asks. The proof catalog
    /// has no details to show, so it keeps its own narrow layout.
    pub fn apply_preview(&mut self) {
        if self.live && self.pinning.is_none() {
            self.preview = self.prefs.preview_pane
        }
    }
    /// Turn the bar to picking for the Dock. It lists the apps and folders
    /// already in the catalog and nothing else: no window is made, no file
    /// is searched for and nothing new is loaded.
    pub fn enter_pin_mode(&mut self, slot: usize) {
        self.pinning = Some(slot);
        self.search.scope = Some(search::PINNABLE);
        self.preview = false;
        self.set("")
    }
    pub fn leave_pin_mode(&mut self) {
        self.pinning = None;
        self.search.scope = None;
        self.apply_preview()
    }
    /// Offer a web search under the results of any typed query. The row is
    /// added here, after ranking, and moved back to the end when files arrive.
    pub fn place_web_row(&mut self) {
        let wanted = self.live
            && self.pinning.is_none()
            && self.answer.is_none()
            && self.query.trim().chars().count() >= 2;
        let id = self
            .search
            .catalog
            .load()
            .rows
            .iter()
            .find(|e| e.kind == Kind::Command && e.target.as_ref() == "web")
            .map(|e| e.id);
        let Some(id) = id.filter(|_| wanted) else {
            self.web_row = false;
            return;
        };
        let at = self.search.hits.iter().position(|h| h.id == id);
        if at.is_some() && !self.web_row {
            // The query asked for the command by name. Leave it where it ranked.
            return;
        }
        self.search.pin_last(id);
        self.web_row = true
    }
    /// Title of a result row. The web row names what it will search for.
    pub fn title(&self, e: &Entry) -> String {
        if self.web_row && e.target.as_ref() == "web" {
            format!("Search the web for “{}”", self.query.trim())
        } else {
            e.title.to_string()
        }
    }
    /// The controls placed somewhere, in order, that this PC can show:
    /// slot, name and current value. An action's value is empty.
    pub fn placed(&self, place: fn(&Placement) -> bool) -> Vec<(usize, String, String)> {
        self.prefs
            .placed(place)
            .into_iter()
            .filter_map(|id| {
                Some((
                    settings::slot(id),
                    id.label().into(),
                    self.network.available(&self.states, id)?,
                ))
            })
            .collect()
    }
    /// The Notch's quick strip.
    pub fn controls(&self) -> Vec<(usize, String, String)> {
        self.placed(|c| c.notch)
    }
    /// The panel's outline as drawn this frame, for the glass behind it.
    pub fn outline(&self) -> Outline {
        let t = self.reveal.x;
        let s = 0.98 + 0.02 * t;
        let width = self.width();
        Outline::Round {
            x: 20. + width / 2. * (1. - s),
            y: 20. - 8. * (1. - t),
            w: width * s,
            h: HEIGHT * s,
            r: 12. * s,
        }
    }
    pub fn home(&mut self) {
        if !self.live || !self.query.is_empty() {
            return;
        }
        let old = self.search.index();
        if self.pinning.is_some() {
            // Picking for the Dock: the apps and the folders, and none of
            // the quick controls, suggestions or recent items.
            self.sections = self.search.sections(false, false, &[], day());
            self.search
                .navigate(old.min(self.search.hits.len().saturating_sub(1)) as isize);
            return self.follow_selection();
        }
        let data = self.search.catalog.load_full();
        let ids: Vec<_> = self
            .placed(|c| c.search)
            .iter()
            .filter_map(|(k, _, _)| {
                data.rows
                    .iter()
                    .find(|e| match *k {
                        11 => e.target.as_ref() == "ms-settings:network-ethernet",
                        // Microphone mute sits on the input device's row.
                        12 => control(e) == Some(8),
                        k => control(e) == Some(k),
                    })
                    .map(|e| e.id)
            })
            .collect();
        self.sections = self.search.sections(
            self.prefs.show_suggested,
            self.prefs.show_recent,
            &ids,
            day(),
        );
        self.search
            .navigate(old.min(self.search.hits.len().saturating_sub(1)) as isize);
        self.follow_selection()
    }
    pub fn reset_blink(&mut self) {
        self.blink = 0.
    }
    fn byte(&self) -> usize {
        self.query
            .char_indices()
            .nth(self.cursor)
            .map_or(self.query.len(), |v| v.0)
    }
    pub fn move_cursor(&mut self, to: usize) {
        self.select_all = false;
        self.cursor = to.min(self.query.chars().count());
        self.reset_blink()
    }
    pub fn edit(&mut self, ch: Option<char>, back: bool) {
        if self.select_all {
            self.query.clear();
            self.move_cursor(0)
        } else if ch.is_none() {
            if back && self.cursor == 0 {
                return;
            }
            if back {
                self.cursor -= 1
            }
            let i = self.byte();
            if i < self.query.len() {
                self.query.remove(i);
            }
        }
        if let Some(ch) = ch {
            if self.query.len() + ch.len_utf8() > 192 {
                return;
            }
            self.query.insert(self.byte(), ch);
            self.cursor += 1
        }
        self.reset_blink();
        self.refresh()
    }
    fn input_shift(&self, r: &Renderer) -> f32 {
        let chip = if self.pinning.is_some() {
            PIN_CHIP_WIDTH
        } else {
            0.
        };
        (r.caret_x(&self.query, self.cursor) - (self.width() - 161. - chip)).max(0.)
    }
    pub fn click_input(&mut self, r: &Renderer, x: f32) {
        self.move_cursor(r.caret_hit(&self.query, x - 60. + self.input_shift(r)))
    }
    pub fn refresh(&mut self) {
        self.status.clear();
        self.dismiss_menu();
        self.hover = Hover::default();
        self.pressed = None;
        self.scroll = Spring::default();
        self.scroll_to = 0.;
        self.selected_y = Spring::new(92.);
        self.answer = search::evaluate(&self.query);
        if self.query.trim().eq_ignore_ascii_case("uuid") {
            self.answer = search::uuid_answer()
        }
        if self.pinning.is_some() {
            // A sum is not something to pin.
            self.answer = None
        }
        self.search.personalized(&self.query, day());
        self.sections.clear();
        self.scrollbar = 0.;
        if self.live && self.query.is_empty() {
            self.home()
        } else {
            self.group()
        }
        self.web_row = false;
        self.place_web_row();
        if let Some(worker) = &self.files {
            worker.request(
                self.search.generation,
                // No file search for a sum, nor while picking for the Dock.
                if self.answer.is_some() || self.pinning.is_some() {
                    ""
                } else {
                    self.query.trim()
                },
            )
        }
        self.follow_selection();
        self.scroll = Spring::new(self.scroll_to);
        self.selected_y = Spring::new(self.selected_top());
        self.queue_icons();
    }
    pub fn set(&mut self, q: &str) {
        self.query.clear();
        self.query.push_str(q);
        self.move_cursor(usize::MAX);
        self.aliasing = false;
        self.argument = None;
        self.refresh()
    }
    pub fn selected(&self) -> Option<&Entry> {
        self.search.entry(self.search.enter()?)
    }

    fn group(&mut self) {
        let mut order = Vec::new();
        let mut hits = self.search.hits.clone();
        for hit in &hits {
            let kind = self.search.entry(hit.id).unwrap().kind;
            if !order.contains(&kind) {
                order.push(kind)
            }
        }
        hits.sort_by_key(|h| {
            order
                .iter()
                .position(|k| *k == self.search.entry(h.id).unwrap().kind)
        });
        self.search.hits = hits
    }
    pub fn install(&mut self, mut data: Inventory) {
        if let Some(cache) = &mut self.icons {
            cache.invalidate()
        }
        let mut picks = Vec::new();
        for preferred in [
            "Vivaldi",
            "Discord",
            "Terminal",
            "File Explorer",
            "Google Chrome",
            "ChatGPT",
            "Claude",
            "T3 Code (Nightly)",
            "Spotify",
            "Visual Studio Code",
        ] {
            if let Some((i, _)) = data
                .apps
                .iter()
                .enumerate()
                .find(|(_, a)| a.name.eq_ignore_ascii_case(preferred))
            {
                picks.push(i)
            }
        }
        let count = picks.len();
        let mut indexed: Vec<_> = data.apps.drain(..).enumerate().collect();
        indexed.sort_by_key(|(i, a)| {
            picks
                .iter()
                .position(|j| j == i)
                .unwrap_or(count + usize::from(a.windows.is_empty()))
        });
        data.apps = indexed.into_iter().map(|(_, a)| a).collect();
        let state = if self.writable {
            storage::read_state().unwrap_or_default()
        } else {
            vec![]
        };
        self.pins = if self.writable {
            let pins = storage::Pins::restore(&state, &mut data.apps);
            data.correlated_windows = platform_win::discovery::running(&mut data.apps);
            pins
        } else {
            storage::Pins::sample(&data.apps)
        };
        let rows = data
            .apps
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let kind = if a.source == "Folder" {
                    Kind::File
                } else {
                    Kind::App
                };
                let alias = match a.name.as_str() {
                    "Terminal" => "wt",
                    "File Explorer" => "files",
                    "Google Chrome" => "chrome",
                    "Visual Studio Code" => "code",
                    _ => "",
                };
                Entry::new(i as u32, &a.name, kind, alias, &a.id, a.source)
            })
            .collect();
        self.inventory = data;
        self.search
            .catalog
            .store(Arc::new(CatalogSnapshot::live(rows)));
        // The new catalog has no rows for the Shelf yet.
        self.index_artifacts();
        self.search.restore(&state);
        if serde_json::from_slice::<serde_json::Value>(&state)
            .ok()
            .is_none_or(|v| v.get("dock_pins").is_none())
        {
            self.persist()
        }
        self.argument = None;
        self.aliasing = false;
        self.refresh()
    }
    pub fn persist(&self) {
        if self.writable && self.inventory.apps.is_empty() {
            if let Some(path) = storage::data_dir().map(|p| p.join("state.json")) {
                let old = std::fs::read(&path).unwrap_or_default();
                if let Err(e) = storage::save(&path, &self.prefs.merge(&old)) {
                    eprintln!("Settings: {e}")
                }
            }
        } else if self.writable {
            if let Some(dir) = storage::data_dir() {
                if let Err(e) = self.pins.write(
                    &dir.join("state.json"),
                    &self.prefs.merge(&self.search.save()),
                ) {
                    eprintln!("State: {e}")
                }
            }
        }
    }
    pub fn queue_icons(&mut self) {
        let rows: Vec<_> = self
            .positions()
            .take_while(|r| r.1 < self.scroll_to + 480.)
            .filter(|r| r.1 + self.row_height() > self.scroll_to + 35.)
            .collect();
        if let Some(cache) = &mut self.icons {
            for (i, _, _) in rows {
                let hit = &self.search.hits[i];
                if let Some(app) = self.inventory.apps.get(hit.id as usize) {
                    cache.request(app, true)
                } else if let Some(e) = self
                    .search
                    .entry(hit.id)
                    .filter(|e| e.kind == Kind::File && !e.target.is_empty())
                {
                    cache.request(
                        &Application {
                            id: e.target.to_string(),
                            icon: format!(
                                "file.{}",
                                std::path::Path::new(e.target.as_ref())
                                    .extension()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                            ),
                            source: "Scoped file",
                            ..Default::default()
                        },
                        true,
                    );
                }
            }
            for app in self.inventory.apps.iter().filter(|a| {
                self.pins.position(&a.id).is_some()
                    || (self.writable
                        && self.prefs.show_open_apps
                        && !a.windows.is_empty()
                        && platform_win::taskbar::eligible(a))
            }) {
                cache.request(app, true)
            }
            // The Windows icons of the pinned shortcuts. The Recycle Bin
            // has two: empty, and holding something.
            for pin in &self.pins.0 {
                let Some(shortcut) = platform_win::shortcuts::find(&pin.id) else {
                    continue;
                };
                let bin = shortcut.id == platform_win::shortcuts::RECYCLE_BIN;
                for (id, full) in [
                    (shortcut.id, false),
                    (platform_win::shortcuts::BIN_FULL, true),
                ] {
                    if (bin || !full) && !cache.images.contains_key(id) {
                        if let Some(icon) = shortcut.icon(full) {
                            cache.request(&icon, true)
                        }
                    }
                }
            }
        }
    }
    pub fn app(&self, e: &Entry) -> Option<&Application> {
        self.inventory
            .apps
            .get(e.id as usize)
            .filter(|a| a.id == e.target.as_ref())
    }
    pub fn width(&self) -> f32 {
        if self.preview {
            960.
        } else {
            700.
        }
    }
    pub fn left(&self) -> f32 {
        if self.preview {
            570.
        } else {
            700.
        }
    }
    pub fn dismiss_menu(&mut self) {
        if let Some(menu) = self.menu.take() {
            self.exiting = Some(menu)
        }
    }
    pub fn show_menu(&mut self, position: Option<(f32, f32)>) {
        if self.pinning.is_some() {
            return;
        }
        let items = if let Some(a) = &self.answer {
            menu::answer_items(a.rgb.is_some())
        } else if let Some(e) = self.selected() {
            if let Some(a) = self.app(e) {
                menu::app_items(a, false, self.pins.position(&a.id).is_some())
            } else if matches!(e.kind, Kind::Toggle | Kind::Settings) {
                menu::setting_items(self.primary())
            } else if let Some(a) = self.artifact(e) {
                menu::shelf_items(a.kind)
            } else {
                menu::generic_items(e.kind == Kind::File)
            }
        } else {
            return;
        };
        let mut menu = Menu::new(items, None, 0);
        let mid = if self.answer.is_some() {
            144.
        } else {
            self.selected_top() - self.scroll_to + self.row_height() / 2.
        };
        let (x, y) = position.unwrap_or((self.left() - menu::WIDTH - 14., mid - 35.));
        menu.x = x.clamp(10., self.width() - menu::WIDTH - 10.);
        menu.y = y.clamp(9., 430. - menu.height());
        self.exiting = None;
        self.menu = Some(menu)
    }
    pub fn action(&self) -> Action {
        self.menu
            .as_ref()
            .map_or(Action::Primary, |m| m.rows[m.selected].action)
    }
    /// Whether a result is already on the Dock.
    pub fn pinned(&self, e: &Entry) -> bool {
        self.app(e)
            .is_some_and(|a| self.pins.position(&a.id).is_some())
    }
    pub fn primary(&self) -> &'static str {
        if self.answer.is_some() {
            return "Copy";
        }
        let Some(e) = self.selected() else {
            return "Open";
        };
        if self.pinning.is_some() {
            return if self.pinned(e) { "Pinned" } else { "Add" };
        }
        if self.app(e).is_some_and(|a| !a.windows.is_empty()) {
            return "Switch";
        }
        if let Some(i) = control(e) {
            if matches!(i, 0..=2 | 10) && matches!(self.states[i].as_str(), "On" | "Off") {
                return "Toggle";
            }
            if matches!(i, 3 | 9) && self.states[i].ends_with('%') {
                return "Set level";
            }
        }
        "Open"
    }
    fn row_height(&self) -> f32 {
        match self.prefs.launcher_density {
            LauncherDensity::Comfortable => 46.,
            LauncherDensity::Compact => 34.,
        }
    }
    fn positions(&self) -> impl Iterator<Item = (usize, f32, bool)> + '_ {
        let mut y = 68.;
        let mut last = None;
        self.search.hits.iter().enumerate().map(move |(i, h)| {
            let kind = self.search.entry(h.id).unwrap().kind;
            let header = if self.sections.is_empty() {
                last != Some(kind)
            } else {
                i == 0 || self.sections[i] != self.sections[i - 1]
            };
            if header {
                y += 24.
            }
            last = Some(kind);
            let top = y;
            y += self.row_height();
            (i, top, header)
        })
    }
    pub fn rows(&self) -> Vec<(usize, f32, bool)> {
        self.visible_rows().collect()
    }
    fn visible_rows(&self) -> impl Iterator<Item = (usize, f32, bool)> + '_ {
        self.positions()
            .map(|(i, y, h)| (i, y - self.scroll.x, h))
            .take_while(|r| r.1 < 463.)
            .filter(|r| r.1 + self.row_height() > 65.)
    }
    fn selected_top(&self) -> f32 {
        self.positions()
            .nth(self.search.index())
            .map_or(92., |r| r.1)
    }
    fn follow_selection(&mut self) {
        let y = self.selected_top();
        let previous = self.scroll_to;
        self.scroll_to = self
            .scroll_to
            .clamp((y + self.row_height() - 439.).max(0.), (y - 92.).max(0.));
        if previous != self.scroll_to {
            self.scrollbar = 1.
        }
    }
    pub fn select(&mut self, i: usize) {
        self.status.clear();
        self.search
            .navigate(i as isize - self.search.index() as isize);
        self.follow_selection();
        self.queue_icons()
    }
    pub fn wheel(&mut self, delta: f32) {
        if self.menu.is_some() || self.answer.is_some() || self.argument.is_some() {
            return;
        }
        let end = self
            .positions()
            .last()
            .map_or(0., |r| (r.1 + self.row_height() - 439.).max(0.));
        self.scrollbar = 1.;
        self.scroll_to = (self.scroll_to - delta * self.row_height()).clamp(0., end);
        let selected = self.search.index();
        let visible = self
            .positions()
            .filter(|r| {
                r.1 >= 65. + self.scroll_to && r.1 + self.row_height() <= 439. + self.scroll_to
            })
            .min_by_key(|r| selected.abs_diff(r.0));
        if let Some((i, _, _)) = visible {
            self.search.navigate(i as isize - selected as isize)
        }
        self.queue_icons()
    }
    pub fn update(&mut self, dt: f32, reduce: bool) -> bool {
        let target = self.selected_top();
        self.scrollbar = if reduce {
            0.
        } else {
            (self.scrollbar - dt * 1.5).max(0.)
        };
        let instant = reduce || !self.prefs.fades;
        let speed = self.prefs.animation_speed.factor();
        let focus = match self.hover.target {
            Some(Hit::Row(i) | Hit::Toggle(i)) => Some(i),
            _ => Some(self.search.index()),
        }
        .filter(|&i| {
            self.search
                .hits
                .get(i)
                .and_then(|h| self.search.entry(h.id))
                .is_some_and(|e| {
                    (e.kind == Kind::Command && !matches!(e.target.as_ref(), "uuid" | "record"))
                        || self
                            .artifact(e)
                            .is_some_and(|a| a.kind == artifacts::Kind::Clip)
                })
        });
        if self.icon_focus != focus {
            self.icon_focus = focus;
            self.icon_elapsed = 0.
        }
        self.icon_elapsed = if reduce || !self.prefs.icon_micro_animations || focus.is_none() {
            1.
        } else {
            (self.icon_elapsed + dt * speed).min(1.)
        };
        let lens = self.hover.target == Some(Hit::Input)
            && self.menu.is_none()
            && !reduce
            && self.prefs.icon_micro_animations;
        let mut moving = self.lens.sway(if lens {1.}else{0.},20.*speed,0.66,dt,reduce || !self.prefs.icon_micro_animations)
            | (self.icon_elapsed<1.) | self.reveal.fade(true, 0.18, 0.14, dt*speed, instant)
            | self.scroll.step(self.scroll_to, 43.*speed, dt, reduce)
            // The plate slides to the chosen row and settles with a slight give.
            | self.selected_y.sway(target, 32.*speed, 0.83, dt, reduce)
            | self.hover.update(dt, instant);
        // A newly chosen row's details seat themselves in the pane once.
        let shown = self
            .search
            .hits
            .get(self.search.index())
            .map(|h| h.id)
            .filter(|_| self.preview && self.answer.is_none());
        if shown != self.detail_of {
            self.detail_of = shown;
            self.detail_in = Spring::default()
        }
        moving |= self.detail_in.fade(true, 0.2, 0.2, dt, instant);
        for (s, v) in self.knobs.iter_mut().zip(&self.states) {
            moving |= s.step(if v == "On" { 1. } else { 0. }, 44., dt, reduce)
        }
        if let Some(m) = &mut self.menu {
            moving |= m.update(dt * speed, instant)
        }
        if let Some(m) = &mut self.exiting {
            if m.reveal.fade(false, 0.13, 0.10, dt * speed, instant) {
                moving = true
            } else {
                self.exiting = None
            }
        }
        moving || self.scrollbar > 0.
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let width = self.width();
        let left = self.left();
        let inside =
            |l: f32, t: f32, w: f32, h: f32| (l..l + w).contains(&x) && (t..t + h).contains(&y);
        if let Some(m) = &self.menu {
            return m.hit(x, y).map(Hit::Menu);
        }
        if inside(width - 73., 15., 57., 34.) {
            return Some(Hit::Esc);
        }
        if inside(14., 8., width - 96., 48.) {
            return Some(Hit::Input);
        }
        if inside(12., 446., 130., 31.) {
            return Some(Hit::Button(Action::Preferences));
        }
        for (hit, dx, w) in FOOT {
            // Picking for the Dock offers Enter alone.
            if (self.pinning.is_none() || hit == Hit::Enter)
                && inside(width - 457. + dx, 445., w, 33.)
            {
                return Some(hit);
            }
        }
        if let Some(a) = &self.answer {
            if inside(14., 106., left - 28., 77.) {
                return Some(Hit::Answer);
            }
            if self.preview {
                if a.rgb.is_some() {
                    for (i, act) in [Action::Hex, Action::Rgb, Action::Hsl]
                        .into_iter()
                        .enumerate()
                    {
                        if inside(left + 22., 250. + i as f32 * 47., 346., 46.) {
                            return Some(Hit::Button(act));
                        }
                    }
                } else if inside(left + 15., 215., 360., 78.) {
                    return Some(Hit::Button(Action::Primary));
                }
            }
            return None;
        }
        if inside(12., 65., left - 24., 374.) {
            for (i, top, _) in self.visible_rows() {
                if (top..top + self.row_height()).contains(&y) {
                    let e = self.search.entry(self.search.hits[i].id)?;
                    return Some(
                        if inside(left - 146., top + self.row_height() / 2. - 17., 90., 34.)
                            && self.switch(e).is_some()
                        {
                            Hit::Toggle(i)
                        } else {
                            Hit::Row(i)
                        },
                    );
                }
            }
        }
        if self.preview {
            let e = self.selected()?;
            if let Some(a) = self.artifact(e) {
                for (act, _, dx, w) in artifact_buttons(a.kind) {
                    if inside(left + dx, 366., *w, 38.) {
                        return Some(Hit::Button(*act));
                    }
                }
            } else if self.app(e).is_some() {
                for (a, dx, w) in BUTTONS {
                    if inside(left + dx, 366., w, 38.) {
                        return Some(Hit::Button(a));
                    }
                }
                if inside(left + 17., 241., 356., 36.) {
                    return Some(Hit::Button(Action::Path));
                }
            } else {
                if self.switch(e).is_some() && inside(left + 150., 211., 90., 34.) {
                    return Some(Hit::PreviewToggle);
                }
                if inside(left + 100., 366., 190., 38.) {
                    return Some(Hit::Button(
                        if matches!(e.kind, Kind::Settings | Kind::Toggle) {
                            Action::Settings
                        } else {
                            Action::Primary
                        },
                    ));
                }
            }
        }
        None
    }
    fn switch(&self, e: &Entry) -> Option<usize> {
        control(e)
            .filter(|&i| matches!(i, 0..=2 | 10) && matches!(self.states[i].as_str(), "On" | "Off"))
    }
    fn switch_view(&self, c: &Canvas, i: usize, x: f32, y: f32, hit: Hit) {
        let t = self.knobs[i].x;
        let hot = self.hover.amount(hit);
        c.wash(x - 7., y - 17., 90., 34., 8., hot);
        c.text(&self.states[i], x + 2., y - 0.5, 28., 12., 1, LIGHT);
        c.switch(x + 38., y - 9.5, t, hot > 0.5, self.pressed == Some(hit))
    }
    pub fn state(&self, e: &Entry) -> String {
        if e.target.as_ref() == "ms-settings:network-ethernet" {
            return self
                .network
                .ethernet
                .as_ref()
                .map(|a| a.speed.clone())
                .unwrap_or_default();
        }
        control(e).map_or_else(String::new, |i| self.states[i].clone())
    }
    fn sheen(&self, i: usize) -> f32 {
        if self.icon_focus == Some(i) {
            self.icon_elapsed
        } else {
            1.
        }
    }
    fn icon(&self, c: &Canvas, e: &Entry, x: f32, y: f32, w: f32, sheen: f32) {
        let amp = (std::f32::consts::PI * sheen).sin().max(0.);
        if self
            .artifact(e)
            .is_some_and(|a| a.kind == artifacts::Kind::Clip)
        {
            return c.mark(Mark::Clip(amp), x, y, w);
        }
        if let Some(img) = self
            .app(e)
            .and_then(|a| self.icons.as_ref()?.images.get(&a.id))
            .or_else(|| self.icons.as_ref()?.images.get(e.target.as_ref()))
        {
            if w > 40. {
                c.glow(
                    x + w * 0.5,
                    y + w * 0.52,
                    w * 1.45,
                    w * 0.94,
                    img.accent(),
                    0.38,
                )
            }
            c.image(img, x, y, w, w);
            return;
        }
        if e.kind == Kind::Command && e.target.as_ref() != "uuid" {
            match e.target.as_ref() {
                "dispatch-claude" => return c.brand(Brand::Claude, x, y, w),
                "dispatch-codex" => return c.brand(Brand::Codex, x, y, w),
                "dispatch" => return c.brand(self.prefs.default_agent_harness.into(), x, y, w),
                "ask" => return c.mark(Mark::Ask(0.42 + amp * 0.52), x, y, w),
                "voiceweb" => return c.mark(Mark::Web(12. + amp * 78.), x, y, w),
                "record" => {
                    return c.mark(
                        Mark::Recording {
                            elapsed: 0.,
                            live: false,
                        },
                        x,
                        y,
                        w,
                    )
                }
                _ => (),
            }
            c.suite_pose(
                match e.target.as_ref() {
                    "dictate" => 0,
                    "hub" | "shelf" => 7,
                    "web" => 2,
                    _ => 1,
                },
                x,
                y,
                w,
                amp,
                sheen,
                1.,
            );
            return;
        }
        let (g, tint) = match self.artifact(e) {
            Some(a) => (crate::shelf::glyph(a.kind), LIGHT),
            None => symbol(e),
        };
        tile(c, g, tint, x, y, w)
    }
    /// The preview pane for something on the Shelf: its picture or the
    /// start of its text, what it is and when it was made, and what can be
    /// done with it.
    fn artifact_detail(&self, c: &Canvas, a: &artifacts::Artifact) {
        use artifacts::Kind as Made;
        let x = self.left();
        let w = self.width() - x;
        let mid = x + w / 2.;
        let picture = self
            .shelf
            .preview
            .as_ref()
            .filter(|p| p.0 == a.id && matches!(a.kind, Made::Shot | Made::Clip))
            .map(|p| &p.1);
        let full_body = self
            .shelf
            .preview_text
            .as_ref()
            .filter(|p| p.0 == a.id)
            .map(|p| p.1.as_str())
            .unwrap_or(&a.text);
        if let Some(img) = picture {
            // The whole capture at its own shape, on the same recessed stage
            // a text is read in, so the pane keeps one layout from a tall
            // shot to a wide clip.
            let (sx, sy, sw, sh) = (x + 24., 80., w - 48., 124.);
            c.well(sx, sy, sw, sh, 8.);
            let k = ((sw - 22.) / img.width as f32).min((sh - 18.) / img.height as f32);
            let (pw, ph) = (img.width as f32 * k, img.height as f32 * k);
            let (px, py) = (mid - pw / 2., sy + (sh - ph) / 2.);
            // The picture's own frame never takes the sheet's ink: a dark
            // keyline outside the edge and a light hairline inside it hold
            // on a white page and a black terminal alike.
            c.inked(false, || {
                c.shadow(px, py, pw, ph, 5., 8.);
                c.ring(
                    px - c.px,
                    py - c.px,
                    pw + 2. * c.px,
                    ph + 2. * c.px,
                    5. + c.px,
                    0,
                    0.72,
                    c.px,
                );
                c.rounded_image(img, px, py, pw, ph, 5., false);
                c.ring(px, py, pw, ph, 5., WHITE, 0.2, c.px);
                if a.kind == Made::Clip {
                    let dur = Timecode::new(a.dur_ms.div_ceil(1000).max(1));
                    c.clip_mark(
                        px + pw - 6.,
                        py + ph - 23.,
                        &dur,
                        1.2,
                        self.sheen(self.search.index()),
                    );
                }
            });
        } else if matches!(a.kind, Made::Text | Made::Transcript | Made::Note) {
            // Full text preview loaded asynchronously off disk (falling back to index snippet).
            c.well(x + 24., 80., w - 48., 124., 8.);
            for (i, line) in wrap(full_body, 46, 6).iter().enumerate() {
                c.text(line, x + 36., 97. + i as f32 * 18., w - 72., 12., 0, LIGHT)
            }
        } else {
            c.glow(mid, 150., 150., 62., WHITE, 0.035);
            c.glow(mid, 168., 44., 6., 0, 0.6);
            if a.kind == Made::Clip {
                let t = self.sheen(self.search.index());
                c.mark(
                    Mark::Clip((t * std::f32::consts::PI).sin()),
                    mid - 36.,
                    91.,
                    72.,
                );
                c.clip_mark(
                    mid + 27.,
                    173.,
                    &Timecode::new(a.dur_ms.div_ceil(1000).max(1)),
                    1.2,
                    t,
                );
            } else {
                tile(c, crate::shelf::glyph(a.kind), LIGHT, mid - 36., 91., 72.)
            }
        }
        c.text_center(&short(&a.title, 38), x + 12., 226., w - 24., 15., 1, WHITE);
        let store = self.shelf.store.as_ref();
        let mut rows = vec![];
        match a.kind {
            Made::Shot => {
                rows.push(("Size", format!("{} × {}", a.w, a.h)));
                rows.push(("Captured", crate::shelf::age(a.at)));
                // What was read from it, where it has been read.
                let read = store.and_then(|s| s.child(a.id, Made::Text));
                rows.push((
                    "Text",
                    read.map_or_else(
                        || "Not read yet".to_owned(),
                        |t| short(&t.text.replace(['\r', '\n'], " "), 34),
                    ),
                ))
            }
            Made::Clip => {
                rows.push(("Resolution", format!("{} × {}", a.w, a.h)));
                rows.push(("Duration", crate::record_host::format_duration(a.dur_ms)));
                rows.push(("Recorded", crate::shelf::age(a.at)));
            }
            Made::Text => {
                let from = a.parent.and_then(|id| store?.get(id));
                rows.push((
                    "From",
                    from.map_or_else(
                        || "A region of the screen".to_owned(),
                        |p| short(&p.title, 34),
                    ),
                ));
                rows.push(("Captured", crate::shelf::age(a.at)))
            }
            Made::Transcript => {
                rows.push(("Kind", "Voice transcript".to_owned()));
                rows.push((
                    "Duration",
                    if a.dur_ms > 0 {
                        format!("{:.1} s", a.dur_ms as f32 / 1000.0)
                    } else {
                        "—".to_owned()
                    },
                ));
                rows.push(("Captured", crate::shelf::age(a.at)));
            }
            Made::Note => {
                rows.push(("Kind", "Assistant note".to_owned()));
                rows.push(("Length", format!("{} chars", full_body.chars().count())));
                rows.push(("Captured", crate::shelf::age(a.at)));
            }
            _ => {
                rows.push(("Kind", crate::shelf::tag(a.kind).to_owned()));
                rows.push(("Captured", crate::shelf::age(a.at)))
            }
        }
        for (i, (label, value)) in rows.iter().enumerate() {
            let y = 260. + i as f32 * 35.;
            c.text(label, x + 27., y, 87., 12.5, 0, DIM);
            c.text(value, x + 108., y, w - 136., 12.5, 1, WHITE);
            c.fill(x + 26., y + 17., w - 52., c.px, 0., WHITE, 0.09)
        }
        for (act, label, dx, bw) in artifact_buttons(a.kind) {
            self.button(c, x + dx, *bw, *act, label)
        }
    }
    pub fn draw(&self, c: &Canvas, p: Palette) {
        let t = self.reveal.x;
        let s = 0.98 + 0.02 * t;
        let width = self.width();
        c.local(20. + width / 2. * (1. - s), 20. - 8. * (1. - t), s, || {
            let hue = self.hue;
            c.panel(0., 0., width, HEIGHT, 12., p);
            let _ink = c.pale_scope(p.light);
            // Light falls on the surface from above the search field.
            c.radial(
                0.,
                0.,
                width,
                HEIGHT,
                12.,
                (width / 2., 0.),
                (width * 0.62, 190.),
                &[(0., WHITE, 0.055), (1., WHITE, 0.)],
                1.,
            );
            c.well(9., 8., width - 18., 48., 8.);
            c.suite_pose(2, 20., 17., 30., self.lens.x, 0., 1.);
            let focused = self.argument.is_none();
            let offset = if focused {
                self.input_shift(c.renderer())
            } else {
                0.
            };
            if focused {
                // The focus line is brightest at its center and gives the
                // lower edge of the field a faint bloom.
                c.clip(9., 30., width - 18., 26., || {
                    c.glow(width / 2., 57., width * 0.4, 12., hue, 0.2)
                });
                c.bars(
                    &[(18., 55., width - 36., 1.)],
                    0.,
                    (18., 55.),
                    (width - 18., 55.),
                    &[
                        (0., hue, 0.),
                        (0.2, hue, 0.66),
                        (0.5, mix(hue, 0xffffff, 0.45), 0.95),
                        (0.8, hue, 0.66),
                        (1., hue, 0.),
                    ],
                    1.,
                )
            }
            // Esc stays beside the mode. Enter and its action live in the footer.
            let chip = if self.pinning.is_some() {
                PIN_CHIP_WIDTH
            } else {
                0.
            };
            if chip > 0. {
                let x = width - 83. - chip;
                c.fill(x, 19., chip, 26., 13., hue, 0.16);
                c.ring(x, 19., chip, 26., 13., hue, 0.5, c.px);
                c.text_center("Pin to Dock", x, 32., chip, 11.5, 1, WHITE)
            }
            c.clip(
                57.,
                10.,
                if chip > 0. {
                    width - 155. - chip
                } else if focused {
                    width - 145.
                } else {
                    272.
                },
                44.,
                || {
                    let x = 60. - offset;
                    if self.select_all && !self.query.is_empty() {
                        // One box around the whole query, with a hairline edge.
                        let w = c.renderer().caret_x(&self.query, usize::MAX);
                        c.fill(x - 3., 17., w + 6., 30., 5., hue, 0.34);
                        c.ring(
                            x - 3.,
                            17.,
                            w + 6.,
                            30.,
                            5.,
                            mix(hue, WHITE, 0.4),
                            0.7,
                            c.px,
                        )
                    }
                    if self.query.is_empty() {
                        c.text(
                            if self.pinning.is_some() {
                                "Find an app or folder"
                            } else {
                                "Search apps, files, settings and commands"
                            },
                            66.,
                            31.,
                            width - 160.,
                            21.,
                            0,
                            DIM,
                        )
                    } else {
                        c.text(&self.query, x, 31., 8192., 21., 0, WHITE)
                    }
                    if focused && !self.select_all {
                        let alpha = if self.blink < 0.5 {
                            1.
                        } else {
                            (0.5 + 0.73 * ((self.blink - 0.5) * std::f32::consts::TAU).cos())
                                .clamp(0., 1.)
                        };
                        let at = x + c.renderer().caret_x(&self.query, self.cursor);
                        c.glow(at + 1., 31.5, 7., 16., hue, 0.3 * alpha);
                        c.fill(at, 19., 2., 25., 1., PEARL, alpha)
                    }
                },
            );
            if let Some(arg) = &self.argument {
                let hint = if self.selected().is_some_and(|e| e.target.as_ref() == "web")
                    && !self.aliasing
                {
                    "Search web"
                } else if self.aliasing {
                    "Alias"
                } else if self.primary() == "Set level" {
                    "Level (0–100)"
                } else {
                    "Arguments"
                };
                c.text(
                    &format!("{hint}   ›   {arg}│"),
                    341.,
                    32.,
                    width - 431.,
                    15.,
                    1,
                    LIGHT,
                )
            }
            c.wash(width - 73., 15., 57., 34., 9., self.hover.amount(Hit::Esc));
            key(c, width - 66., 21., 43., "Esc");
            c.fill(0., 64., width, c.px, 0., WHITE, 0.15);
            let left = self.left();
            if self.preview {
                c.fill(
                    left,
                    65.,
                    width - left - 1.,
                    374.,
                    0.,
                    if p.base == 0x15161b {
                        0x090a0e
                    } else {
                        0x060607
                    },
                    1.,
                );
            }
            if let Some(answer) = &self.answer {
                self.answer_view(c, answer)
            } else if self.search.hits.is_empty() {
                c.text("No matches", 28., 120., 320., 19., 1, WHITE);
                c.text(
                    "Try an app name or a shorter query.",
                    28.,
                    151.,
                    520.,
                    15.,
                    0,
                    DIM,
                )
            } else {
                c.clip(0., 65., left, 374., || {
                    // The plate reaches a little toward the row it is
                    // gliding to, and is whole again as it settles there.
                    let reach = (self.selected_y.v * 0.011).clamp(-7., 7.);
                    c.plate(
                        12.,
                        self.selected_y.x - self.scroll.x + 1. + reach.min(0.),
                        left - 24.,
                        self.row_height() - 2. + reach.abs(),
                        8.,
                    );
                    for (i, y, header) in self.visible_rows() {
                        let e = self.search.entry(self.search.hits[i].id).unwrap();
                        let app = self.app(e);
                        let selected = self.search.index() == i;
                        if header {
                            let label = self.sections.get(i).copied().unwrap_or(match e.kind {
                                Kind::App => "APPLICATIONS",
                                // The only files offered to the Dock are folders.
                                Kind::File if self.pinning.is_some() => "FOLDERS",
                                Kind::File => "FILES",
                                Kind::Settings => "WINDOWS SETTINGS",
                                Kind::Command => "SUITE",
                                Kind::Toggle => "QUICK CONTROLS",
                                Kind::Capture => "CAPTURES",
                                Kind::Transcript => "TRANSCRIPTS",
                                Kind::Note => "NOTES",
                            });
                            // A micro-header and a hairline that runs out to
                            // the edge of the list.
                            let rule = 36. + c.measure(label, 11.5, 1);
                            c.text(label, 26., y - 12., 260., 11.5, 1, DIM);
                            c.linear(
                                rule,
                                c.snap(y - 12.),
                                (left - 26. - rule).max(0.),
                                c.px,
                                0.,
                                true,
                                &[(0., WHITE, 0.11), (1., WHITE, 0.)],
                            )
                        }
                        let h = self.row_height();
                        let mid = y + h / 2.;
                        c.wash(
                            12.,
                            y + 1.,
                            left - 24.,
                            h - 2.,
                            8.,
                            self.hover
                                .amount(Hit::Row(i))
                                .max(self.hover.amount(Hit::Toggle(i))),
                        );
                        if selected {
                            c.glyph(Glyph::Return, left - 49., mid - 9., 18., LIGHT)
                        }
                        let compact = self.prefs.launcher_density == LauncherDensity::Compact;
                        let size = if compact { 22. } else { 28. };
                        let web = self.web_row && e.target.as_ref() == "web";
                        if web {
                            // The same globe the notch turns into while it searches.
                            c.meridian_globe(26., mid - size / 2., size, 0.6, hue)
                        } else {
                            self.icon(c, e, 26., mid - size / 2., size, self.sheen(i))
                        }
                        if app.is_some_and(|a| !a.windows.is_empty()) {
                            c.running(18., mid, 16., true, if selected { 1. } else { 0. })
                        }
                        let compact = compact || !self.sections.is_empty();
                        c.label(
                            &self.title(e),
                            if compact { 62. } else { 72. },
                            if compact { mid } else { mid - 9. },
                            left - 230.,
                            if compact { 13. } else { 13.5 },
                            1,
                            WHITE,
                            &self.query,
                        );
                        if let Some(a) = self.artifact(e).filter(|_| !compact) {
                            let (kind, size, age) = crate::shelf::caption(a);
                            let y = mid + 9.;
                            c.text(kind, 72., y, 164., 12., 0, DIM);
                            if !size.is_empty() {
                                c.text(&size, 154., y, 110., 11.5, 2, LIGHT);
                            }
                            c.text_right(&age, left - 234., y, 80., 11.5, 0, DIM);
                        } else if !compact {
                            let subtitle = if let Some(a) = app {
                                if a.source == "MSIX" {
                                    "Windows  ›  Packaged app".into()
                                } else {
                                    std::path::Path::new(&a.target).parent().map_or_else(
                                        || a.source.to_owned(),
                                        |p| p.display().to_string(),
                                    )
                                }
                            } else if web {
                                "Opens in your default browser".into()
                            } else {
                                description(e)
                            };
                            c.text(&subtitle, 72., mid + 9., left - 205., 12., 0, DIM);
                        }
                        if let Some(a) =
                            self.artifact(e).filter(|a| a.kind == artifacts::Kind::Clip)
                        {
                            c.clip_mark(
                                left - 61.,
                                mid - 7.,
                                &Timecode::new(a.dur_ms.div_ceil(1000).max(1)),
                                1.,
                                self.sheen(i),
                            );
                        } else if let Some(k) = self.switch(e) {
                            self.switch_view(c, k, left - 139., mid, Hit::Toggle(i))
                        } else {
                            let mut hint = self.state(e);
                            if self.pinning.is_some() {
                                // What is on the Dock already says so.
                                hint = if self.pinned(e) {
                                    "Pinned".into()
                                } else {
                                    String::new()
                                }
                            } else if self.sections.get(i) == Some(&"RECENTLY OPENED") {
                                let mins = search::timestamp()
                                    .saturating_sub(self.search.last_opened(e.id))
                                    / 60;
                                hint = match mins {
                                    0 => "Just now".into(),
                                    1..60 => format!("{mins} min ago"),
                                    _ => format!("{} h ago", mins / 60),
                                };
                            } else if hint.is_empty() && e.kind == Kind::Settings {
                                hint = "Settings".into()
                            } else if let Some(a) = self.artifact(e) {
                                // The word its Shelf cell carries.
                                hint = crate::shelf::tag(a.kind).into()
                            } else if web {
                                hint = "Web".into()
                            }
                            if !hint.is_empty() {
                                let tagged = e.kind.artifact();
                                if hint == "Settings" || hint == "Pinned" || web || tagged {
                                    let w = if web || tagged { 44. } else { 68. };
                                    c.ring(
                                        left - 101. - w / 2.,
                                        mid - 10.,
                                        w,
                                        20.,
                                        5.,
                                        WHITE,
                                        0.15,
                                        c.px,
                                    )
                                }
                                c.text_center(&hint, left - 145., mid, 88., 11.5, 1, LIGHT)
                            }
                        }
                    }
                    if self.scrollbar > 0. {
                        let total = self
                            .positions()
                            .last()
                            .map_or(0., |v| v.1 + self.row_height() - 65.);
                        if total > 374. {
                            let thumb = (374. * 374. / total).max(28.);
                            c.fill(
                                left - 9.,
                                65. + (374. - thumb) * self.scroll.x / (total - 374.),
                                6.,
                                thumb,
                                3.,
                                WHITE,
                                self.scrollbar.min(0.38),
                            );
                        }
                    }
                });
                if self.preview {
                    if let Some(e) = self.selected() {
                        // A touch small and clear at first, then in place.
                        let a = self.detail_in.x;
                        let k = 0.985 + 0.015 * a;
                        c.clip(left, 65., width - left, 374., || {
                            c.fade(a, || {
                                c.stretch((left + width) / 2., 252., k, k, || self.detail(c, e))
                            })
                        })
                    }
                }
            }
            if self.preview {
                c.fill(left, 64., c.px, 375., 0., WHITE, 0.065)
            }
            c.fill(0., 439., width, c.px, 0., WHITE, 0.14);
            c.wash(
                12.,
                446.,
                130.,
                31.,
                8.,
                self.hover.amount(Hit::Button(Action::Preferences)),
            );
            c.glyph(Glyph::Gear, 19., 452., 18., WHITE);
            c.text("Settings", 43., 461., 52., 12., 1, WHITE);
            key(c, 98., 451., 43., "Ctrl ,");
            if self.status.is_empty() {
                // Picking for the Dock counts what can be picked.
                let scope = self.search.scope;
                let count = self
                    .search
                    .catalog
                    .load()
                    .rows
                    .iter()
                    .filter(|e| scope.is_none_or(|kinds| kinds.contains(&e.kind)))
                    .count();
                c.text(
                    &format!("{count} items"),
                    153.,
                    461.,
                    width - 617.,
                    12.,
                    0,
                    DIM,
                );
            } else if self.preview {
                c.text(&self.status, 153., 461., width - 617., 12., 0, LIGHT)
            } else {
                // A dark chip on any material, with its own pale ink.
                c.inked(false, || {
                    c.panel(20., 393., 270., 36., 12., POPUP);
                    c.text(&self.status, 33., 411., 244., 12., 1, WHITE)
                })
            }
            for (hit, dx, w) in FOOT {
                c.wash(
                    width - 457. + dx,
                    445.,
                    w - 2.,
                    33.,
                    8.,
                    self.hover.amount(hit),
                )
            }
            let mut x = width - 451.;
            let picking = self.pinning.is_some();
            for (k, title, w, advance) in [
                (
                    "Tab",
                    if self.answer.is_none()
                        && self
                            .selected()
                            .is_some_and(|e| matches!(e.kind, Kind::Settings | Kind::Toggle))
                    {
                        "Settings"
                    } else {
                        "Arguments"
                    },
                    35.,
                    117.,
                ),
                ("Ctrl K", "Actions", 48., 109.),
                ("Ctrl P", "Preview", 48., 110.),
                ("Enter", self.primary(), 44., 110.),
            ] {
                // Picking for the Dock takes Enter alone.
                if !picking || k == "Enter" {
                    key(c, x, 451., w, k);
                    c.text(title, x + w + 7., 461., advance - w - 4., 11.5, 1, DIM)
                }
                x += advance
            }
            if let Some(menu) = self.menu.as_ref().or(self.exiting.as_ref()) {
                menu.draw(c)
            }
        })
    }
    fn detail(&self, c: &Canvas, e: &Entry) {
        if let Some(a) = self.artifact(e) {
            return self.artifact_detail(c, a);
        }
        let x = self.left();
        let w = self.width() - x;
        let mid = x + w / 2.;
        let web = self.web_row && e.target.as_ref() == "web";
        // The icon stands on a lit floor, so the pane has a stage instead
        // of a flat field.
        c.glow(mid, 150., 150., 62., WHITE, 0.035);
        c.glow(mid, 168., 44., 6., 0, 0.6);
        if web {
            c.meridian_globe(mid - 36., 91., 72., 0.6, self.hue)
        } else {
            self.icon(c, e, mid - 36., 91., 72., self.sheen(self.search.index()))
        }
        c.text_center(
            &short(&self.title(e), 27),
            x + 12.,
            187.,
            w - 24.,
            21.,
            1,
            WHITE,
        );
        if let Some(a) = self.app(e) {
            let open = !a.windows.is_empty();
            let caption = match a.windows.len() {
                0 => "Application".to_owned(),
                1 => "1 window open".to_owned(),
                n => format!("{n} windows open"),
            };
            c.text_center(
                &caption,
                x + 12.,
                212.,
                w - 24.,
                12.,
                0,
                if open { LIGHT } else { DIM },
            );
            c.wash(
                x + 17.,
                241.,
                356.,
                36.,
                9.,
                self.hover.amount(Hit::Button(Action::Path)),
            );
            c.glyph(Glyph::Copy, x + 343., 251., 16., LIGHT);
            for (i, (label, value)) in [
                ("Path", short(&a.target, 27)),
                (
                    "Source",
                    if a.source == "MSIX" {
                        "Windows".to_owned()
                    } else {
                        a.source.to_string()
                    },
                ),
                ("Launches", self.search.visits(e.id).to_string()),
            ]
            .iter()
            .enumerate()
            {
                let y = 260. + i as f32 * 35.;
                c.text(label, x + 27., y, 87., 12.5, 0, DIM);
                c.text(value, x + 108., y, w - 156., 12.5, 1, WHITE);
                c.fill(x + 26., y + 17., w - 52., c.px, 0., WHITE, 0.09)
            }
            for (act, dx, bw) in BUTTONS {
                let title = match act {
                    Action::Primary => self.primary(),
                    Action::New => "New Window",
                    _ => {
                        if self.pins.position(&a.id).is_some() {
                            "Pinned"
                        } else {
                            "Pin to Dock"
                        }
                    }
                };
                self.button(c, x + dx, bw, act, title);
            }
        } else if web || e.kind == Kind::File {
            // Files and the web row use the same caption and labelled rows
            // as apps, so the pane keeps one layout.
            let (caption, rows) = if web {
                (
                    "Web search".to_owned(),
                    [
                        ("Opens in", "Default browser".to_owned()),
                        ("Query", short(&self.query, 27)),
                    ],
                )
            } else {
                (
                    file_kind(&e.target),
                    [
                        ("Location", short(&description(e), 30)),
                        ("Path", short(&e.target, 27)),
                    ],
                )
            };
            c.text_center(&caption, x + 12., 212., w - 24., 12., 0, DIM);
            for (i, (label, value)) in rows.iter().enumerate() {
                let y = 260. + i as f32 * 35.;
                c.text(label, x + 27., y, 87., 12.5, 0, DIM);
                c.text(value, x + 108., y, w - 136., 12.5, 1, WHITE);
                c.fill(x + 26., y + 17., w - 52., c.px, 0., WHITE, 0.09)
            }
            self.button(c, mid - 95., 190., Action::Primary, "Open")
        } else {
            if let Some(i) = self.switch(e) {
                self.switch_view(c, i, mid - 38., 228., Hit::PreviewToggle)
            } else {
                c.text_center(&short(&self.state(e), 34), x, 239., w, 16., 1, LIGHT)
            }
            let details = control(e).map_or_else(
                || description(e),
                |i| {
                    [
                        "Connect to nearby wireless networks",
                        "Connect wireless accessories",
                        "Use dark colors in Windows and apps",
                        "Adjust the active display from 0 to 100%",
                        "Reduce blue light after sunset",
                        "Silence notification banners",
                        "Manage wireless connections",
                        "Default playback device",
                        "Default recording device",
                        "Set master volume from 0 to 100%",
                        "Silence all playback on this device",
                    ][i]
                        .to_string()
                },
            );
            c.text_center(&details, x + 12., 296., w - 24., 14., 1, WHITE);
            c.text_center(&short(&e.target, 40), x + 12., 324., w - 24., 12., 2, DIM);
            let settings = matches!(e.kind, Kind::Settings | Kind::Toggle);
            self.button(
                c,
                mid - 95.,
                190.,
                if settings {
                    Action::Settings
                } else {
                    Action::Primary
                },
                if settings { "Open Settings" } else { "Open" },
            )
        }
    }
    fn button(&self, c: &Canvas, x: f32, w: f32, a: Action, label: &str) {
        let hit = Hit::Button(a);
        if a == Action::Primary {
            // The pearl key: lit from above and a pixel off the pane, flat
            // and seated while it is held.
            if self.pressed == Some(hit) {
                c.fill(x, 366., w, 38., 8., 0xdcdce2, 1.)
            } else {
                c.fill(x, 367.5, w, 38., 8., 0, 0.4);
                c.linear(
                    x,
                    366.,
                    w,
                    38.,
                    8.,
                    false,
                    &[(0., 0xf9f9fb, 1.), (1., 0xe3e3e9, 1.)],
                )
            }
        } else {
            // A quiet key beside it: the same shape, a hairline rim and a
            // breath of light along its top edge.
            c.fill(x, 366., w, 38., 8., WHITE, 0.055);
            c.ring(x, 366., w, 38., 8., WHITE, 0.12, c.px);
            c.fill(x + 8., 366. + c.px, w - 16., c.px, 0., WHITE, 0.07)
        }
        if a == Action::Primary {
            if self.pressed != Some(hit) {
                c.fill(x, 366., w, 38., 8., 0xffffff, self.hover.amount(hit));
            }
        } else {
            c.wash(
                x,
                366.,
                w,
                38.,
                8.,
                self.hover.amount(hit) + if self.pressed == Some(hit) { 0.8 } else { 0. },
            );
        }
        let pin = a == Action::Pin;
        if pin {
            c.glyph(
                if label == "Pinned" {
                    Glyph::Check
                } else {
                    Glyph::Pin
                },
                x + 11.,
                377.,
                16.,
                LIGHT,
            )
        }
        let dx = if pin { 18. } else { 0. };
        c.text_center(
            label,
            x + dx,
            384.5,
            w - dx,
            12.5,
            1,
            if a == Action::Primary { INK } else { WHITE },
        )
    }
    fn answer_view(&self, c: &Canvas, a: &Answer) {
        let left = self.left();
        c.text(
            if a.rgb.is_some() {
                "COLOR CONVERSION"
            } else {
                "RESULT"
            },
            26.,
            88.,
            300.,
            11.,
            1,
            DIM,
        );
        c.plate(14., 106., left - 28., 77., 8.);
        c.wash(
            14.,
            106.,
            left - 28.,
            77.,
            8.,
            self.hover.amount(Hit::Answer),
        );
        if let Some(n) = a.rgb {
            c.fill(30., 121., 48., 48., 10., n, 1.);
            c.sheen(30., 121., 48., 48., 10.)
        } else {
            c.text("=", 40., 143., 45., 29., 1, LIGHT)
        }
        c.text(
            &a.text,
            94.,
            144.,
            left - 128.,
            if a.text.len() > 26 { 16. } else { 23. },
            1,
            WHITE,
        );
        if let Some(n) = a.rgb {
            c.text("CHANNELS", 27., 219., 150., 11., 1, DIM);
            for (i, (name, val, tint)) in [
                ("R", n >> 16, 0xff768b),
                ("G", n >> 8 & 255, PEARL),
                ("B", n & 255, 0x82aeff),
            ]
            .into_iter()
            .enumerate()
            {
                let y = 252. + i as f32 * 34.;
                c.text(name, 28., y, 22., 13., 2, tint);
                c.fill(51., y - 2., 113., 5., 2.5, WHITE, 0.09);
                c.fill(51., y - 2., 113. * val as f32 / 255., 5., 2.5, tint, 1.);
                c.text(&val.to_string(), 177., y, 41., 13., 2, WHITE)
            }
        }
        if !self.preview {
            return;
        }
        if let Some(n) = a.rgb {
            c.glow(left + 195., 163., 209., 115., n, 0.35);
            c.fill(left + 32., 92., 326., 142., 17., n, 1.);
            c.sheen(left + 32., 92., 326., 142., 17.);
            for (i, (k, value)) in ["HEX", "RGB", "HSL"].into_iter().zip(colors(n)).enumerate() {
                let y = 273. + i as f32 * 47.;
                let hot = self
                    .hover
                    .amount(Hit::Button([Action::Hex, Action::Rgb, Action::Hsl][i]));
                c.wash(left + 22., y - 23., 346., 46., 10., hot);
                c.glow(left + 340., y, 15., 15., LIGHT, 0.42 * hot);
                c.text(k, left + 34., y, 65., 12., 1, DIM);
                c.text(&value, left + 103., y, 219., 14., 2, WHITE);
                c.glyph(Glyph::Copy, left + 332., y - 8., 16., LIGHT);
                c.fill(left + 32., y + 23., 326., c.px, 0., WHITE, 0.1)
            }
        } else {
            c.wash(
                left + 15.,
                215.,
                360.,
                78.,
                12.,
                self.hover.amount(Hit::Button(Action::Primary)),
            );
            c.glow(left + 195., 226., 191., 160., WHITE, 0.08);
            c.text_center(&self.query, left + 15., 195., 360., 16., 0, DIM);
            c.text_center(
                &a.text,
                left + 10.,
                252.,
                370.,
                if a.text.len() > 16 { 15. } else { 36. },
                1,
                WHITE,
            );
            key(c, left + 76., 383., 44., "Enter");
            c.text("Copy", left + 127., 393., 40., 12., 1, LIGHT);
            key(c, left + 184., 383., 34., "Ctrl");
            key(c, left + 222., 383., 44., "Enter");
            c.text("Paste", left + 273., 393., 44., 12., 1, LIGHT);
        }
    }
}
/// Caption for a file row, read from the name alone so drawing never
/// touches the disk. A name without an extension is taken as a folder.
fn file_kind(target: &str) -> String {
    match std::path::Path::new(target)
        .extension()
        .and_then(|e| e.to_str())
    {
        Some(e) if e.len() <= 5 => format!("{} file", e.to_uppercase()),
        Some(_) => "File".into(),
        None => "Folder".into(),
    }
}
fn short(s: &str, n: usize) -> String {
    let len = s.chars().count();
    if len <= n {
        return s.to_owned();
    }
    format!(
        "{}…{}",
        s.chars().take(n / 2).collect::<String>(),
        s.chars().skip(len - n / 2 + 1).collect::<String>()
    )
}
pub fn colors(n: u32) -> [String; 3] {
    let (r, g, b) = (n >> 16, n >> 8 & 255, n & 255);
    let rgb = format!("rgb({r}, {g}, {b})");
    let [r, g, b] = [r, g, b].map(|v| v as f32 / 255.);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let l = (max + min) / 2.;
    let h = if d == 0. {
        0.
    } else if r == max {
        ((g - b) / d).rem_euclid(6.)
    } else if g == max {
        (b - r) / d + 2.
    } else {
        (r - g) / d + 4.
    };
    let s = if d == 0. {
        0.
    } else {
        d / (1. - (2. * l - 1.).abs())
    };
    [
        format!("#{n:06X}"),
        rgb,
        format!("hsl({:.0}, {:.0}%, {:.0}%)", h * 60., s * 100., l * 100.),
    ]
}
pub fn control(e: &Entry) -> Option<usize> {
    if e.kind != Kind::Toggle {
        return None;
    }
    match e.title.as_ref() {
        "Master Volume" => Some(9),
        "Mute" => Some(10),
        _ => search::TOGGLES
            .iter()
            .position(|(name, _, _)| *name == e.title.as_ref()),
    }
}
fn description(e: &Entry) -> String {
    if e.kind == Kind::File {
        return e.synonym.to_string();
    }
    if e.kind == Kind::Command {
        return if e.target.starts_with("dispatch") {
            "Sable  ›  Agents"
        } else {
            "Sable  ›  Suite"
        }
        .into();
    }
    let category = match control(e) {
        Some(0 | 6) => "Network & internet",
        Some(1) => "Bluetooth & devices",
        Some(2) => "Personalization",
        Some(3 | 4) => "System  ›  Display",
        Some(7..=10) => "System  ›  Sound",
        _ if e.target.contains("privacy") => "Privacy & security",
        _ if e.target.contains("network") => "Network & internet",
        _ => "System",
    };
    format!("{category}  ›  {}", e.title)
}
fn symbol(e: &Entry) -> (Glyph, u32) {
    use Glyph::*;
    let g = match control(e) {
        Some(i) => [
            Wifi, Bluetooth, Moon, Sun, Night, BellOff, Airplane, Volume, Mic, Volume, Volume,
        ][i],
        None if e.kind == Kind::File => File,
        None if e.kind == Kind::Command => Sparkles,
        None => [
            ("privacy", Shield),
            ("display", Display),
            ("keyboard", Keyboard),
            ("network", Network),
            ("power", Battery),
            ("sound", Volume),
            ("bluetooth", Bluetooth),
            ("time", Clock),
            ("apps", Grid),
        ]
        .into_iter()
        .find(|(v, _)| e.target.contains(v))
        .map_or(if e.kind == Kind::App { Grid } else { Sliders }, |(_, g)| g),
    };
    (
        g,
        match g {
            Wifi | Bluetooth | Network => LIGHT,
            Sun | Night => LIGHT,
            Volume | Mic => LIGHT,
            _ => LIGHT,
        },
    )
}
/// A glyph on a tinted tile: the icon of a row that has no picture.
fn tile(c: &Canvas, g: Glyph, tint: u32, x: f32, y: f32, w: f32) {
    c.linear(
        x,
        y,
        w,
        w,
        w * 0.27,
        false,
        &[(0., tint, 0.21), (1., tint, 0.07)],
    );
    c.ring(x, y, w, w, w * 0.27, tint, 0.2, c.px);
    c.glyph(g, x + w * 0.18, y + w * 0.18, w * 0.64, tint)
}
/// A keycap. Lit from above, with a darker lower edge like a pressed key.
pub fn key(c: &Canvas, x: f32, y: f32, w: f32, s: &str) {
    c.linear(
        x,
        y,
        w,
        21.,
        6.,
        false,
        &[(0., WHITE, 0.11), (1., WHITE, 0.05)],
    );
    c.ring_linear(
        x,
        y,
        w,
        21.,
        6.,
        &[(0., WHITE, 0.2), (1., WHITE, 0.08)],
        1.,
        c.px,
    );
    c.fill(x + 6., y + 21., w - 12., c.px, 0., 0, 0.5);
    c.text_center(s, x, y + 10., w, 11., 1, 0xdbdae6)
}
#[test]
fn preview_layout() {
    let mut bar = Launcher::new(false);
    assert_eq!(bar.width(), 700.);
    bar.preview = true;
    assert_eq!(bar.width(), 960.);
    assert_eq!(bar.width() - bar.left(), 390.);
    for _ in 0..8 {
        let rows = bar.rows();
        assert!(rows.iter().any(|r| r.0 == bar.search.index()));
        assert!(rows
            .iter()
            .any(|r| r.0 == bar.search.index() && r.1 + bar.row_height() <= 439.));
        bar.select(bar.search.index() + 1);
        bar.update(1., true);
    }
    assert_eq!(colors(0x8b5cf6)[1], "rgb(139, 92, 246)")
}
#[cfg(test)]
mod interactions {
    use super::*;
    fn populated() -> Launcher {
        let mut bar = Launcher::new(true);
        let apps = (0..14)
            .map(|i| Application {
                id: format!("app-{i}"),
                name: format!("Studio {i}"),
                target: "C:/Apps/Studio.exe".into(),
                windows: vec![(1, 1)],
                ..Default::default()
            })
            .collect();
        bar.install(Inventory {
            apps,
            ..Default::default()
        });
        bar.set("studio");
        bar
    }
    /// Picking for the Dock lists the apps and folders of the catalog and
    /// nothing else, whatever is typed: no setting, no command, no sum, no
    /// web search and no file search. Leaving puts the bar back as it was.
    #[test]
    fn pin_mode_lists_apps_and_folders_only() {
        let mut apps: Vec<Application> = (0..6)
            .map(|i| Application {
                id: format!("app-{i}"),
                name: format!("Studio {i}"),
                target: "C:/Apps/Studio.exe".into(),
                ..Default::default()
            })
            .collect();
        apps.push(Application {
            id: "folder-1".into(),
            name: "Studio Assets".into(),
            icon: "C:/Work/Studio Assets".into(),
            source: "Folder",
            ..Default::default()
        });
        let mut b = Launcher::new(true);
        b.install(Inventory {
            apps,
            ..Default::default()
        });
        b.prefs.preview_pane = true;
        b.apply_preview();
        let kinds = |b: &Launcher| -> Vec<Kind> {
            b.search
                .hits
                .iter()
                .map(|h| b.search.entry(h.id).unwrap().kind)
                .collect()
        };
        let pinnable = |b: &Launcher| kinds(b).iter().all(|k| matches!(k, Kind::App | Kind::File));
        b.set("wifi");
        assert!(kinds(&b)
            .iter()
            .any(|k| !matches!(k, Kind::App | Kind::File)));
        b.enter_pin_mode(2);
        assert_eq!(b.pinning, Some(2));
        assert!(!b.preview && b.query.is_empty() && b.width() == 700.);
        // With nothing typed: every app and the folder, under two headings.
        assert!(pinnable(&b));
        assert_eq!(kinds(&b).len(), 7);
        assert_eq!(kinds(&b).iter().filter(|k| **k == Kind::File).count(), 1);
        assert!(b
            .sections
            .iter()
            .all(|s| ["APPLICATIONS", "FOLDERS"].contains(s)));
        assert!(b.sections.contains(&"FOLDERS"));
        for query in [
            "studio", "display", "2+2", "uuid", "capture", "s", "#ff8800",
        ] {
            b.set(query);
            assert!(pinnable(&b), "{query}");
            assert!(b.answer.is_none() && !b.web_row, "{query}");
            assert_eq!(b.pinning, Some(2))
        }
        b.set("wifi");
        assert!(b.search.hits.is_empty());
        // A folder can be picked, and says what Enter will do.
        b.set("studio assets");
        assert_eq!(b.selected().unwrap().kind, Kind::File);
        assert_eq!(b.primary(), "Add");
        // An app already on the Dock says so.
        b.set("studio");
        let at = b
            .search
            .hits
            .iter()
            .position(|h| b.search.entry(h.id).unwrap().target.as_ref() == "app-0")
            .unwrap();
        b.select(at);
        assert!(b.pinned(b.selected().unwrap()));
        assert_eq!(b.primary(), "Pinned");
        // Enter is the one key the footer offers, and no menu opens.
        let w = b.width();
        assert_eq!(b.hit(w - 457. + 340., 460.), Some(Hit::Enter));
        for dx in [10., 130., 240.] {
            assert_eq!(b.hit(w - 457. + dx, 460.), None)
        }
        b.show_menu(None);
        assert!(b.menu.is_none());
        b.leave_pin_mode();
        assert!(b.pinning.is_none() && b.search.scope.is_none() && b.preview);
        b.set("wifi");
        assert!(!b.search.hits.is_empty());
        b.set("2+2");
        assert!(b.answer.is_some())
    }
    #[test]
    fn wired_home() {
        let mut b = populated();
        b.network.ethernet = Some(settings::EthernetInfo {
            name: "Ethernet 2".into(),
            connected: true,
            speed: "2.5 Gbps".into(),
        });
        b.states[2] = "On".into();
        b.set("");
        let has = |b: &Launcher, name: &str| {
            b.search
                .hits
                .iter()
                .any(|h| b.search.entry(h.id).unwrap().title.as_ref() == name)
        };
        assert!(!has(&b, "Wi-Fi") && has(&b, "Ethernet") && has(&b, "Dark Mode"));
        for c in &mut b.prefs.controls {
            c.search &= c.id != ControlId::Ethernet
        }
        b.home();
        assert!(!has(&b, "Ethernet"));
        b.wheel(-500.);
        b.update(1., true);
        assert!(b.rows().iter().any(|r| r.0 == b.search.hits.len() - 1));
        b.set("wifi");
        assert!(has(&b, "Wi-Fi"));
    }
    #[test]
    fn hit_targets() {
        let mut b = populated();
        for (x, y, expected) in [
            (125., 34., Hit::Input),
            (915., 30., Hit::Esc),
            (122., 115., Hit::Row(0)),
            (652., 388., Hit::Button(Action::Primary)),
            (736., 388., Hit::Button(Action::New)),
            (883., 388., Hit::Button(Action::Pin)),
            (723., 257., Hit::Button(Action::Path)),
            (41., 457., Hit::Button(Action::Preferences)),
            (539., 457., Hit::Tab),
            (639., 457., Hit::Actions),
            (760., 457., Hit::Preview),
            (913., 457., Hit::Enter),
        ] {
            assert_eq!(b.hit(x, y), Some(expected))
        }
        assert_eq!(b.hit(572., 348.), None);
        b.show_menu(Some((949., 430.)));
        let m = b.menu.as_ref().unwrap();
        assert!(m.x + menu::WIDTH <= b.width() && m.y + m.height() <= 439.);
        for i in 0..m.rows.len() {
            assert!((0..m.height() as i32)
                .any(|dy| b.hit(m.x + 11., m.y + dy as f32) == Some(Hit::Menu(i))))
        }
        assert_eq!(b.hit(125., 34.), None);
        b.set("dark");
        b.states[2] = "On".into();
        let i = b
            .search
            .hits
            .iter()
            .position(|h| control(b.search.entry(h.id).unwrap()) == Some(2))
            .unwrap();
        b.select(i);
        b.update(1., true);
        let y = b.rows().iter().find(|r| r.0 == i).unwrap().1;
        assert_eq!(b.hit(466., y + 20.), Some(Hit::Toggle(i)));
        assert_eq!(b.hit(770., 228.), Some(Hit::PreviewToggle));
        assert_eq!(b.hit(770., 382.), Some(Hit::Button(Action::Settings)));
        assert_eq!(b.knobs[2].x, 1.);
        b.states[2] = "Off".into();
        assert!(b.update(0.01, false));
        assert!((0. ..1.).contains(&b.knobs[2].x));
        b.set("#8B5CF6");
        for (i, a) in [Action::Hex, Action::Rgb, Action::Hsl]
            .into_iter()
            .enumerate()
        {
            assert_eq!(b.hit(804., 273. + 47. * i as f32), Some(Hit::Button(a)));
        }
    }
    /// Hover, the selection plate and the caret are three separate things.
    #[test]
    fn hover_caret_and_selection() {
        let mut b = populated();
        let top = b.selected_y.x;
        // Hovering a row washes it and leaves the selection where it was.
        b.hover.target = Some(Hit::Row(3));
        assert!(b.update(0.06, false));
        let wash = b.hover.amount(Hit::Row(3));
        assert!(wash > 0. && wash < 1.);
        assert_eq!((b.search.index(), b.selected_y.x), (0, top));
        b.update(1., false);
        assert_eq!(b.hover.amount(Hit::Row(3)), 1.);
        // Leaving fades the wash out instead of dropping it.
        b.hover.target = None;
        b.update(0.05, false);
        let fading = b.hover.amount(Hit::Row(3));
        assert!(fading > 0. && fading < 1.);
        b.update(1., false);
        assert_eq!(b.hover.amount(Hit::Row(3)), 0.);
        // The plate slides to a new row, overshoots by less than three
        // pixels and comes to rest exactly on it.
        b.select(2);
        let goal = b.selected_top();
        assert!(goal > top);
        let mut peak = top;
        let mut frames = 0;
        while b.update(1. / 165., false) {
            peak = peak.max(b.selected_y.x);
            frames += 1;
            assert!(frames < 400)
        }
        assert_eq!(b.selected_y.x, goal);
        assert!(peak >= goal && peak < goal + 3.);
        // Moving the caret restarts its blink and ends a select-all.
        b.blink = 0.9;
        b.select_all = true;
        b.move_cursor(2);
        assert_eq!((b.blink, b.select_all, b.cursor), (0., false, 2));
        // Typing over a select-all replaces the whole query.
        b.select_all = true;
        b.edit(Some('s'), false);
        assert_eq!((b.query.as_str(), b.cursor, b.select_all), ("s", 1, false))
    }
    #[test]
    fn web_row_and_preview_default() {
        let mut b = populated();
        let web = |b: &Launcher| {
            b.search
                .hits
                .iter()
                .position(|h| b.search.entry(h.id).unwrap().target.as_ref() == "web")
        };
        // A typed query gets the web row last, and the best match stays selected.
        assert!(b.web_row);
        assert_eq!(web(&b), Some(b.search.hits.len() - 1));
        assert_eq!(b.search.index(), 0);
        let row = b.search.entry(b.search.hits.last().unwrap().id).unwrap();
        assert_eq!(b.title(row), "Search the web for “studio”");
        // Files that arrive later land above it.
        let g = b.search.generation;
        b.search
            .add_file(g, "Studio notes.txt", "C:/Work/Studio notes.txt", "Work");
        b.place_web_row();
        assert_eq!(web(&b), Some(b.search.hits.len() - 1));
        assert_eq!(b.search.index(), 0);
        // Asked for by name, the command ranks on its own and keeps its title.
        b.set("web");
        assert!(!b.web_row && web(&b).is_some());
        // The home list and answers get no added web row.
        b.set("");
        assert!(!b.web_row);
        b.set("2+2");
        assert!(b.answer.is_some() && !b.web_row);
        // Nothing matches: the web row is the one result, ready for Enter.
        b.set("zzqxjv kkpw");
        assert!(b.web_row);
        assert_eq!(b.search.hits.len(), 1);
        assert_eq!(b.selected().unwrap().target.as_ref(), "web");

        b.prefs.preview_pane = false;
        b.apply_preview();
        assert_eq!(b.width(), 700.);
        b.prefs.preview_pane = true;
        b.apply_preview();
        assert_eq!(b.width(), 960.);
        // The proof catalog keeps its narrow layout whatever the setting.
        let mut proof = Launcher::new(false);
        proof.apply_preview();
        assert!(!proof.preview)
    }
    #[test]
    fn density_keeps_hits_scroll_and_actions_in_sync() {
        for (density, h) in [
            (LauncherDensity::Compact, 34.),
            (LauncherDensity::Comfortable, 46.),
        ] {
            let mut b = populated();
            b.prefs.launcher_density = density;
            assert_eq!(b.row_height(), h);
            for delta in [0., -1., -100., 100.] {
                b.wheel(delta);
                b.update(1., true);
                for (i, y, _) in b.rows() {
                    if (65. ..439.).contains(&(y + h / 2.)) {
                        assert_eq!(b.hit(100., y + h / 2.), Some(Hit::Row(i)))
                    }
                }
                let mid = b.selected_top() - b.scroll.x + h / 2.;
                b.show_menu(None);
                let m = b.menu.as_ref().unwrap();
                assert!(m.y <= mid && mid < m.y + m.height() + 10.);
                b.dismiss_menu();
            }
        }
    }
    #[test]
    fn scroll_and_slide() {
        let mut b = populated();
        b.select(1);
        assert!(b.update(1. / 165., false));
        assert!(b.selected_y.x > 92. && b.selected_y.x < 146.);
        b.wheel(-3.);
        assert!(b.update(1. / 165., false));
        assert!(b.scroll.x > 0. && b.scroll.x < b.scroll_to);
        b.wheel(-100.);
        b.update(1., true);
        assert_eq!(b.rows().last().unwrap().1 + b.row_height(), 439.);
        b.wheel(100.);
        assert!(!b.update(1., true));
        assert_eq!(b.scroll.x, 0.);
    }
}

#[test]
fn editing() {
    let mut b = Launcher::new(true);
    b.set("a🦀b");
    b.move_cursor(b.cursor - 1);
    b.edit(Some('é'), false);
    assert_eq!(b.query, "a🦀éb");
    b.edit(None, true);
    assert_eq!(b.query, "a🦀b");
    b.move_cursor(0);
    b.edit(None, false);
    assert_eq!(b.query, "🦀b");
    b.move_cursor(usize::MAX);
    assert_eq!(b.cursor, 2);
    b.select_all = true;
    b.edit(Some('k'), false);
    assert_eq!(b.query, "k");
    unsafe { windows::Win32::System::Ole::OleInitialize(None).unwrap() };
    {
        let r = Renderer::new().unwrap();
        b.set("Hello world");
        b.click_input(&r, 60. + r.caret_x(&b.query, 4));
        assert_eq!(b.cursor, 4);
        b.move_cursor(b.cursor + 1);
        assert_eq!(b.cursor, 5);
    }
    unsafe { windows::Win32::System::Ole::OleUninitialize() }
}
