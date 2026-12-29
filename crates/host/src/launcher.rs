use platform_win::{
    discovery::{Application, Inventory},
    icons, settings, storage,
};
use render::*;
use std::sync::Arc;
pub const HEIGHT: f32 = 484.;
use crate::menu::{self, Action, Menu};
#[cfg(test)]
pub mod actor;
mod answers;
mod cards;
mod classic;
mod direct;
// Keep single-line layout bounded, with room for long or encoded paths.
const QUERY_LIMIT: usize = 8 * 1024;
pub mod keys;
pub mod look;
mod places;
#[cfg(test)]
pub mod review;
mod rows;
pub mod sample;
mod settle;
mod stage;
mod streamlined;
pub use keys::keycaps;
use places::{Form, END, TOP};
/// The command that asks Sable what was typed, by its target.
pub const ASK: &str = "asktyped";
/// Whether these words ask something. More than one, so that an app called
/// "Who" is still found first.
fn is_question(words: &str) -> bool {
    let words = words.trim();
    let first = words.split_whitespace().next().unwrap_or("");
    let asks = [
        "what", "what's", "what’s", "why", "how", "when", "where", "who", "which", "is", "are",
        "does", "do", "can", "could", "should",
    ];
    words.contains(' ')
        && (words.ends_with('?') || asks.iter().any(|a| a.eq_ignore_ascii_case(first)))
}
#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum Hit {
    Input,
    ClearQuery,
    Filter(SearchCategory),
    Categories,
    Esc,
    Row(usize),
    Toggle(usize),
    PreviewToggle,
    Divider,
    Button(Action),
    Tab,
    Actions,
    Preview,
    Enter,
    Menu(usize),
    Answer,
    /// Something of the file that is looked at.
    Look(look::On),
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
/// Stable order across the native buttons, Ctrl+number keys and Settings.
const FILTERS: [(SearchCategory, Glyph, &str); 5] = [
    (SearchCategory::Apps, Glyph::Grid, "Apps  Ctrl 1"),
    (SearchCategory::Files, Glyph::Folder, "Files  Ctrl 2"),
    (SearchCategory::Actions, Glyph::Command, "Actions  Ctrl 3"),
    (SearchCategory::Settings, Glyph::Sliders, "Settings  Ctrl 4"),
    (SearchCategory::Shelf, Glyph::Shelf, "Shelf  Ctrl 5"),
];
const FILTER_STEP: f32 = 35.;
fn category_kinds(category: SearchCategory) -> Option<&'static [Kind]> {
    use SearchCategory::*;
    match category {
        All => None,
        Apps => Some(&[Kind::App]),
        Files => Some(&[Kind::File]),
        Actions => Some(&[Kind::Command, Kind::Toggle]),
        Settings => Some(&[Kind::Settings]),
        Shelf => Some(&[Kind::Capture, Kind::Transcript, Kind::Note]),
    }
}
pub struct Launcher {
    pub prefs: Preferences,
    pub category: SearchCategory,
    pub network: settings::Network,
    pub sections: Vec<&'static str>,
    pub cursor: usize,
    pub select_all: bool,
    anchor: Option<usize>,
    pub blink: f32,
    pub scrollbar: f32,
    pub files: Option<crate::live::FileWorker>,
    destination: Option<direct::Target>,
    checks: direct::Checks,
    pub(super) file_elapsed: f32,
    live: bool,
    pub search: Search,
    pub query: String,
    pub answer: Option<Answer>,
    /// What the answer is about, for the drawing beside it.
    figure: answers::Figure,
    pub menu: Option<Menu>,
    pub exiting: Option<Menu>,
    pub hover: Hover<Hit>,
    pub pressed: Option<Hit>,
    /// The selection, which travels from one place to the next.
    pub plate: rows::Plate,
    pub scroll: Spring,
    pub scroll_to: f32,
    knobs: [Spring; 11],
    pub pins: storage::Pins,
    pub writable: bool,
    pub argument: Option<String>,
    pub reveal: Spring,
    /// The mark the pointer has come to, and for how many seconds. A mark
    /// keeps still once its gesture is over.
    gesture: (Option<Moving>, f32),
    icon_elapsed: f32,
    icon_focus: Option<usize>,
    pub status: String,
    pub states: settings::States,
    pub inventory: Inventory,
    /// Its apps as Ask can name them, from the first words that may ask.
    names: std::cell::OnceCell<voice::apps::Apps>,
    pub preview: bool,
    pub resizing: Option<u16>,
    pub aliasing: bool,
    pub icons: Option<icons::Cache>,
    /// The web search row was added under the results for this query,
    /// so Enter on it searches for the query itself.
    pub web_row: bool,
    /// The row that asks Sable was added for this query in the same way.
    pub ask_row: bool,
    /// What was typed is a request, so that row goes before everything.
    /// Settled as it is typed: files that come later move nothing.
    request: bool,
    /// The accent, as it reads on the Search surface.
    pub hue: u32,
    /// Search is picking an app or a folder for the Dock, and this is the
    /// slot the next one goes to. Only apps and folders are listed, Enter
    /// adds, and the bar stays open.
    pub pinning: Option<usize>,
    /// The Shelf: the store its rows come from, and the work behind it.
    pub shelf: crate::shelf::Shelf,
    /// The Shelf's cards as they are dealt, carried and put down.
    deck: cards::Deck,
    /// The preview pane seating what it shows: 0 as a new row is chosen,
    /// 1 once its details stand in place.
    detail_in: Spring,
    result_in: Spring,
    /// The row the pane last showed, so a change of row is seen once.
    detail_of: Option<u32>,
    /// How far the panel stands open: 0 is the field alone, 1 the whole
    /// panel. It only leaves 1 when Search opens compact.
    grow: Spring,
    /// The list was asked for with nothing typed, so a compact Search shows
    /// it until it is next closed or cleared.
    peek: bool,
    settle: settle::Settle,
    /// The light over the stage, and where the pointer is in the panel.
    light: LightField,
    pointer: Option<(f32, f32)>,
    /// How far the preview pane still is from where it is going: one when
    /// it has just been closed, minus one when it has just been opened.
    pane: Spring,
    /// Where the pointer went down, to tell a drag from a click.
    pub press_at: (f32, f32),
    /// When the selection last moved, to tell a held key from single steps.
    stepped: Option<std::time::Instant>,
    /// The last save failed, and the loop has not looked at it yet.
    pub owed: std::cell::Cell<bool>,
    /// Folders open in Sable, so what is found can be looked into.
    pub looks: bool,
    look: Option<look::Look>,
    look_wants: (Vec<::files::preview::Ask>, Vec<u64>),
    /// From the top of its thumb to the pointer that holds it.
    grip: f32,
}
/// Steps closer together than this come from a key held down.
const HELD: std::time::Duration = std::time::Duration::from_millis(70);
/// The height of the field alone, which is the whole of a compact Search.
const FIELD: f32 = 64.;
/// The panel's width with the list alone, and with the preview pane open.
const NARROW: f32 = 700.;
const WIDE: f32 = 960.;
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
            category: SearchCategory::All,
            network: Default::default(),
            sections: vec![],
            cursor: 0,
            select_all: false,
            anchor: None,
            blink: 0.,
            scrollbar: 0.,
            files: None,
            destination: None,
            checks: Default::default(),
            file_elapsed: 0.,
            live,
            search,
            query: String::with_capacity(192),
            answer: None,
            figure: Default::default(),
            menu: None,
            exiting: None,
            hover: Hover::default(),
            pressed: None,
            plate: Default::default(),
            scroll: Spring::default(),
            scroll_to: 0.,
            knobs: [Spring::default(); 11],
            pins: storage::Pins::default(),
            writable: false,
            argument: None,
            reveal: Spring::new(1.),
            gesture: (None, 0.),
            icon_elapsed: 1.,
            icon_focus: None,
            status: String::new(),
            states: settings::unknown(),
            inventory: Inventory::default(),
            names: Default::default(),
            preview: live,
            resizing: None,
            aliasing: false,
            icons: None,
            web_row: false,
            ask_row: false,
            request: false,
            hue: VIOLET,
            pinning: None,
            shelf: Default::default(),
            deck: Default::default(),
            detail_in: Spring::new(1.),
            result_in: Spring::new(1.),
            detail_of: None,
            grow: Spring::new(1.),
            peek: false,
            settle: Default::default(),
            light: Default::default(),
            pointer: None,
            pane: Spring::default(),
            press_at: (0., 0.),
            stepped: None,
            owed: Default::default(),
            looks: false,
            look: None,
            look_wants: Default::default(),
            grip: 0.,
        }
    }
    /// Whether the list and footer belong on screen. A compact Search shows
    /// its field alone until there is something to answer.
    fn wants_room(&self) -> bool {
        !self.prefs.search_compact
            || self.peek
            || !self.query.is_empty()
            || self.category != SearchCategory::All
            || self.pinning.is_some()
            || self.argument.is_some()
            || self.menu.is_some()
    }
    /// Grow to the whole panel, or shrink to the field. The panel gives a
    /// little as it lands at Full, and stops short of that at Balanced.
    fn open_to_fit(&mut self, dt: f32, reduce: bool) -> bool {
        let to = f32::from(self.wants_room());
        if self.prefs.balanced_motion {
            self.grow.step(to, 38., dt, reduce)
        } else {
            self.grow.sway(to, 25., 0.88, dt, reduce)
        }
    }
    /// Nothing but the field shows, so no key may act on a hidden row.
    pub fn collapsed(&self) -> bool {
        !self.wants_room()
    }
    /// Show the list of a compact Search with nothing typed.
    pub fn expand(&mut self) {
        self.peek = true
    }
    /// The panel's height as drawn this frame. It grows out of the field as
    /// Search opens and draws back into it as it closes.
    pub fn height(&self) -> f32 {
        FIELD + (HEIGHT - FIELD) * self.grow.x.max(0.) * self.unfolded()
    }
    /// How much of the panel has come out of the field: fast at first, and
    /// slower as it lands.
    fn unfolded(&self) -> f32 {
        let left = 1. - self.reveal_time();
        1. - left * left * left
    }
    /// The way through the opening, by the clock: `reveal` eases it.
    fn reveal_time(&self) -> f32 {
        if self.reveal.x >= 1. {
            1.
        } else {
            self.reveal.v.clamp(0., 1.)
        }
    }
    /// How much of Search shows. The field is there from the first frame,
    /// and as it closes it goes once the panel is back in it.
    pub fn light_through(&self, closing: bool) -> f32 {
        let t = self.reveal_time();
        if closing {
            let t = (t / 0.35).min(1.);
            t * t * (3. - 2. * t)
        } else {
            f32::from(t > 0.)
        }
    }
    /// How far the panel stands in from the left of its window. The window
    /// keeps the wider size while the preview pane is on its way.
    pub fn inset(&self) -> f32 {
        20. + (self.room() - self.width()) / 2.
    }
    /// The width the window needs.
    pub fn room(&self) -> f32 {
        if self.preview || self.pane.x != 0. {
            WIDE
        } else {
            NARROW
        }
    }
    /// Open the preview pane, or close it, as part of the panel.
    pub fn toggle_preview(&mut self) {
        let was = self.pane_share();
        self.preview = !self.preview;
        self.pane = Spring::new(was - f32::from(self.preview))
    }
    /// How far the preview pane is open.
    fn pane_share(&self) -> f32 {
        (f32::from(self.preview) + self.pane.x).clamp(0., 1.)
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
        use artifacts::Kind as Made;
        use search::ShelfType;
        self.search.index_shelf(store.rows().filter_map(|a| {
            let media = match a.kind {
                Made::Shot => ShelfType::Image,
                Made::Clip => ShelfType::Recording,
                Made::Text => ShelfType::Text,
                Made::Transcript => ShelfType::Transcript,
                Made::Note => ShelfType::Note,
                Made::File => return None,
            };
            let text = if a.kind == Made::Shot {
                store
                    .child(a.id, Made::Text)
                    .map_or(&*a.text, |ocr| &*ocr.text)
            } else {
                &a.text
            };
            Some((
                crate::shelf::row_kind(a.kind)?,
                &*a.title,
                a.id,
                Some(media),
                text,
            ))
        }))
    }
    /// Open with the preview pane the way Settings asks. The proof catalog
    /// has no details to show, so it keeps its own narrow layout.
    pub fn apply_preview(&mut self) {
        self.resizing = None;
        self.peek = false;
        self.pane = Spring::default();
        self.grow = Spring::new(f32::from(self.wants_room()));
        if self.live && self.pinning.is_none() {
            self.preview = self.prefs.preview_pane
        }
    }
    /// Turn the bar to picking for the Dock. It lists the apps and folders
    /// already in the catalog and nothing else: no window is made, no file
    /// is searched for and nothing new is loaded.
    pub fn enter_pin_mode(&mut self, slot: usize) {
        self.search.shelf_type = None;
        self.category = SearchCategory::All;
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
    /// Offer a web search and Ask under the results of any typed query. The
    /// rows are added here, after ranking, and moved back to the end when
    /// files arrive. A request to Sable goes before every result.
    pub fn place_web_row(&mut self) {
        let wanted = self.live
            && self.destination.as_ref().is_none_or(direct::Target::web)
            && self.category == SearchCategory::All
            && self.pinning.is_none()
            && self.answer.is_none()
            && self.query.trim().chars().count() >= 2;
        let web = self.offered("web", wanted, self.web_row);
        let ask = self.offered(ASK, wanted && self.destination.is_none(), self.ask_row);
        (self.web_row, self.ask_row) = (web.is_some(), ask.is_some());
        let (first, ask) = match ask {
            Some(id) if self.request => (Some(id), None),
            ask => (None, ask),
        };
        // A question is for Sable before it is for a search engine.
        let mut last = [web, ask];
        if is_question(&self.query) {
            last.reverse()
        }
        let mut ids = last.into_iter().flatten();
        match (ids.next(), ids.next()) {
            (Some(a), Some(b)) => self.search.pin_last(&[a, b]),
            (Some(a), None) => self.search.pin_last(&[a]),
            _ => (),
        }
        if let Some(id) = first {
            self.search.pin_first(id)
        }
    }
    /// The command to offer with this query. None where the query asked for
    /// it by name, and it stays where it ranked.
    fn offered(&self, target: &str, wanted: bool, placed: bool) -> Option<u32> {
        if !wanted {
            return None;
        }
        let catalog = self.search.catalog.load();
        let mut rows = catalog.rows.iter();
        let id = rows
            .find(|e| e.kind == Kind::Command && e.target.as_ref() == target)?
            .id;
        (placed || !self.search.hits.iter().any(|h| h.id == id)).then_some(id)
    }
    /// Whether the words ask Sable to do something it knows, and name no
    /// result. "Open Notepad" does, and "Open House" does not where no app
    /// has that name.
    fn is_request(&self) -> bool {
        let words = self.query.trim();
        // One word alone is looked for, whatever it asks elsewhere.
        if !self.live || !self.prefs.ask_acts || !words.contains(' ') {
            return false;
        }
        let best = self.search.hits.first();
        let named = best.and_then(|h| self.search.entry(h.id)).is_some_and(|e| {
            let title = e.title.get(..words.len());
            title.is_some_and(|t| t.eq_ignore_ascii_case(words))
        });
        if named {
            return false;
        }
        // Read as Ask reads them when they are sent, so that the row in
        // front is one that Sable can do.
        let apps = || voice::apps::Apps::new(self.inventory.apps.clone(), &[]);
        let context = voice::understand::Context {
            apps: self.names.get_or_init(apps),
            prefs: &self.prefs,
            front: None,
            last: None,
        };
        voice::understand::understand(words, &context).is_some()
    }
    /// How many results there are, without the rows that were only added.
    pub fn found(&self) -> usize {
        self.search.hits.len() - usize::from(self.web_row) - usize::from(self.ask_row)
    }
    /// The row that asks Sable what was typed.
    fn ask_row_is(&self, e: &Entry) -> bool {
        self.ask_row && e.target.as_ref() == ASK
    }
    /// Title of a result row. The rows for the web and for Ask name what
    /// they will search for and ask.
    pub fn title(&self, e: &Entry) -> String {
        if self.ask_row_is(e) {
            format!("Ask Sable: {}", self.query.trim())
        } else if self.web_row && e.target.as_ref() == "web" {
            let query = self.query.trim();
            // No dictionary is kept on this PC, so a word is defined there.
            match query.split_once(' ') {
                Some((ask, word)) if ask.eq_ignore_ascii_case("define") => {
                    format!("Define “{}”", word.trim())
                }
                _ => format!("Search the web for “{query}”"),
            }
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
        Outline::Round {
            x: self.inset(),
            y: 20.,
            w: self.width(),
            h: self.height(),
            r: 24.,
        }
    }
    pub fn home(&mut self) {
        if !self.live || !self.query.is_empty() || self.category != SearchCategory::All {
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
        self.set_stage();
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
    pub fn selection(&self) -> Option<(usize, usize)> {
        if self.select_all && !self.query.is_empty() {
            return Some((0, self.query.chars().count()));
        }
        self.anchor
            .filter(|&at| at != self.cursor)
            .map(|at| (at.min(self.cursor), at.max(self.cursor)))
    }
    fn range(&self) -> std::ops::Range<usize> {
        let (a, b) = self.selection().unwrap_or((self.cursor, self.cursor));
        let byte = |n| {
            self.query
                .char_indices()
                .nth(n)
                .map_or(self.query.len(), |p| p.0)
        };
        byte(a)..byte(b)
    }
    pub fn selected_text(&self) -> &str {
        &self.query[self.range()]
    }
    pub fn extend(&mut self, to: usize) {
        let from = if self.select_all {
            0
        } else {
            self.anchor.unwrap_or(self.cursor)
        };
        self.move_cursor(to);
        self.anchor = Some(from);
    }
    pub fn paste(&mut self, text: &str) {
        let range = self.range();
        let capacity = if let Some(arg) = &self.argument {
            512usize.saturating_sub(arg.len())
        } else {
            QUERY_LIMIT.saturating_sub(self.query.len() - range.len())
        };
        let mut chunk = String::new();
        for ch in text.chars() {
            let c = match ch {
                '\r' | '\n' | '\t' if chunk.ends_with(' ') => continue,
                '\r' | '\n' | '\t' => ' ',
                c if c.is_control() => continue,
                c => c,
            };
            if chunk.len() + c.len_utf8() > capacity {
                if self.argument.is_none() {
                    self.status = "Too long to paste into Search".into();
                    return;
                }
                break;
            }
            chunk.push(c)
        }
        if chunk.is_empty() {
            return;
        }
        if let Some(arg) = &mut self.argument {
            arg.push_str(&chunk);
            return;
        }
        let to = self.query[..range.start].chars().count() + chunk.chars().count();
        self.query.replace_range(range, &chunk);
        self.move_cursor(to);
        self.refresh()
    }
    pub fn move_cursor(&mut self, to: usize) {
        self.anchor = None;
        self.select_all = false;
        self.cursor = to.min(self.query.chars().count());
        self.reset_blink()
    }
    pub fn edit(&mut self, ch: Option<char>, back: bool) {
        if let Some((at, _)) = self.selection() {
            self.query.replace_range(self.range(), "");
            self.move_cursor(at)
        } else if ch.is_none() {
            self.anchor = None;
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
            self.select_all = false;
            self.anchor = None;
            if self.query.len() + ch.len_utf8() > QUERY_LIMIT {
                self.status = "Search is full".into();
                return;
            }
            self.query.insert(self.byte(), ch);
            self.cursor += 1
        }
        // Clearing the last of the query closes a compact Search again.
        self.peek &= !self.query.is_empty();
        self.reset_blink();
        self.refresh()
    }
    pub fn choose_category(&mut self, category: SearchCategory) {
        self.choose_filter(category, None);
    }
    pub fn choose_filter(&mut self, category: SearchCategory, filter: Option<search::ShelfType>) {
        let filter = if category == SearchCategory::Shelf {
            filter
        } else {
            None
        };
        if self.pinning.is_some()
            || self.argument.is_some()
            || (self.category == category && self.search.shelf_type == filter)
        {
            return;
        }
        self.search.shelf_type = filter;
        if category == SearchCategory::Shelf && self.category != category {
            self.deck.stack()
        }
        self.category = category;
        self.search.scope = category_kinds(category);
        self.refresh();
        self.reset_blink();
    }
    pub fn filter_key(&mut self, digit: usize) {
        if digit == 0 {
            self.choose_category(SearchCategory::All)
        } else if let Some(&(group, ..)) = FILTERS.get(digit - 1) {
            self.toggle_category(group)
        }
    }
    pub fn toggle_category(&mut self, group: SearchCategory) {
        self.choose_category(if group == self.category {
            SearchCategory::All
        } else {
            group
        });
    }
    fn has_filters(&self) -> bool {
        self.pinning.is_none()
            && self.argument.is_none()
            && (self.prefs.search_filters || self.category != SearchCategory::All)
    }
    fn filters_left(&self) -> f32 {
        if self.streamlined() && self.has_filters() {
            return self.width()
                - if self.category == SearchCategory::Shelf {
                    190.
                } else {
                    138.
                };
        }
        self.width()
            - 82.
            - if self.has_filters() {
                FILTER_STEP * FILTERS.len() as f32
            } else {
                0.
            }
    }
    fn clear_visible(&self) -> bool {
        self.argument.is_none() && self.pinning.is_none() && !self.query.is_empty()
    }
    fn input_right(&self) -> f32 {
        if self.pinning.is_some() {
            self.width() - 90. - PIN_CHIP_WIDTH
        } else if self.argument.is_some() {
            329.
        } else {
            self.filters_left() - if self.clear_visible() { 40. } else { 10. }
        }
    }
    fn input_shift(&self, r: &Renderer) -> f32 {
        (r.caret_x(&self.query, self.cursor) - (self.input_right() - 69.)).max(0.)
    }
    pub fn click_input(&mut self, r: &Renderer, x: f32, extend: bool) {
        let to = r.caret_hit(&self.query, x - 60. + self.input_shift(r));
        if extend {
            self.extend(to)
        } else {
            self.move_cursor(to)
        }
    }
    pub fn refresh(&mut self) {
        self.status.clear();
        self.dismiss_menu();
        self.hover = Hover::default();
        self.pressed = None;
        self.scroll = Spring::default();
        self.scroll_to = 0.;
        let had_result = self.full_answer();
        self.destination = direct::Target::parse(&self.query).filter(|d| {
            self.live
                && self.pinning.is_none()
                && (self.category == SearchCategory::All
                    || (self.category == SearchCategory::Files && !d.web()))
        });
        if self.destination.is_some() {
            self.answer = None;
        } else {
            self.work_out();
        }
        if !had_result && self.full_answer() {
            self.result_in = Spring::default();
        }
        if self.destination.is_some() {
            self.put_destination();
        } else if let Some(kinds) =
            category_kinds(self.category).filter(|_| self.query.trim().is_empty())
        {
            self.search.browse(kinds);
        } else {
            self.search.personalized(&self.query, day());
        }
        self.sections.clear();
        self.scrollbar = 0.;
        if self.live && self.query.is_empty() {
            self.home()
        } else if !self.query.trim().is_empty() || self.category == SearchCategory::All {
            self.group()
        }
        (self.web_row, self.ask_row) = (false, false);
        self.request = self.destination.is_none() && self.is_request();
        self.place_web_row();
        self.file_elapsed = 0.;
        if let Some(worker) = &mut self.files {
            worker.request(
                self.search.generation,
                // No file search for a sum, nor while picking for the Dock.
                if self.answer.is_some()
                    || self.destination.is_some()
                    || self.pinning.is_some()
                    || !matches!(self.category, SearchCategory::All | SearchCategory::Files)
                {
                    ""
                } else {
                    self.query.trim()
                },
            )
        }
        self.follow_selection();
        self.scroll = Spring::new(self.scroll_to);
        self.plate.seat(self.goal());
        self.queue_icons();
    }
    pub fn set(&mut self, q: &str) {
        // A whole-field replacement from UI Automation bypasses paste.
        if q.len() > QUERY_LIMIT {
            self.status = "Too long to paste into Search".into();
            return;
        }
        self.query.clear();
        self.query.push_str(q);
        self.move_cursor(usize::MAX);
        self.aliasing = false;
        self.argument = None;
        self.peek &= !q.is_empty();
        self.refresh()
    }
    pub fn clear_session(&mut self) {
        self.search.shelf_type = None;
        self.category = SearchCategory::All;
        self.search.scope = None;
        self.set("");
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
        self.names.take();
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
    /// Go by the pins and by what Search learned in settings that could only
    /// be read now. Before the first scan of apps there is neither, and the
    /// scan reads them itself.
    pub fn adopt(&mut self, state: &[u8]) {
        if !self.inventory.apps.is_empty() {
            self.pins = storage::Pins::restore(state, &mut self.inventory.apps);
            self.search.restore(state)
        }
    }
    /// Save the settings. The storage keeps those it could not save, and the
    /// loop has it try again: see `App::check_state`.
    pub fn persist(&self) {
        if self.writable && self.inventory.apps.is_empty() {
            if let Some(path) = storage::data_dir().map(|p| p.join("state.json")) {
                let old = storage::read_state().unwrap_or_default();
                if let Err(e) = storage::save(&path, &self.prefs.merge(&old)) {
                    self.owed.set(true);
                    eprintln!("Settings: {e}")
                }
            }
        } else if self.writable {
            if let Some(dir) = storage::data_dir() {
                let old = storage::read_state().unwrap_or_default();
                let state = storage::over(&old, &self.search.save());
                if let Err(e) = self
                    .pins
                    .write(&dir.join("state.json"), &self.prefs.merge(&state))
                {
                    self.owed.set(true);
                    eprintln!("State: {e}")
                }
            }
        }
    }
    pub fn queue_icons(&mut self) {
        let rows: Vec<_> = self
            .places()
            .take_while(|p| p.y < self.scroll_to + 480.)
            .filter(|p| p.y + p.h > self.scroll_to + 35.)
            .map(|p| p.i)
            .collect();
        if let Some(cache) = &mut self.icons {
            for i in rows {
                let hit = &self.search.hits[i];
                // A program that joined the list after the catalog was built
                // has no row: its place is not a row's number.
                if let Some(app) = self.inventory.apps.get(hit.id as usize).filter(|a| {
                    self.search
                        .entry(hit.id)
                        .is_some_and(|e| a.id == e.target.as_ref())
                }) {
                    cache.request(app, true)
                } else if let Some(e) = self.search.entry(hit.id).filter(|e| {
                    self.destination.is_none() && e.kind == Kind::File && !e.target.is_empty()
                }) {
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
    /// The panel's width as drawn this frame.
    pub fn width(&self) -> f32 {
        NARROW + (WIDE - NARROW) * self.pane_share()
    }
    /// The width of the list. The preview pane stands at its end.
    pub fn left(&self) -> f32 {
        NARROW + (self.divider() - NARROW) * self.pane_share()
    }
    /// Where the pane starts once it is open. Everything in it is placed by
    /// this, and by `WIDE`, so it is uncovered whole and never squeezed.
    fn divider(&self) -> f32 {
        WIDE - self.resizing.unwrap_or(self.prefs.preview_width) as f32
    }
    // Keep fixed-size actions grouped around the centre at every divider position.
    fn control_origin(&self) -> f32 {
        (WIDE + self.divider() - 390.) / 2.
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
        let mut items = if let Some(a) = &self.answer {
            menu::answer_items(a.rgb.is_some())
        } else if let Some(e) = self.selected() {
            if let Some(a) = self.app(e) {
                menu::app_items(a, false, self.pins.position(&a.id).is_some())
            } else if matches!(e.kind, Kind::Toggle | Kind::Settings) {
                menu::setting_items(self.primary())
            } else if let Some(a) = self.artifact(e) {
                menu::shelf_items(a.kind)
            } else if self.file_actions(e) && self.looks_at().is_none() {
                menu::file_items()
            } else {
                menu::generic_items(e.kind == Kind::File)
            }
        } else {
            return;
        };
        if self.looks_at().is_some() {
            let file = self.has_file();
            items.splice(1..1, menu::look_items(file));
        }
        let mut menu = Menu::new(items, None, 0);
        menu.over = true;
        menu.title = match self.selected().filter(|_| self.answer.is_none()) {
            Some(e) => self.title(e).into(),
            None => "Answer".into(),
        };
        // The keys open it from the chosen row, over the word beside Enter.
        let l = &self.plate;
        let mid = if self.answer.is_some() {
            144.
        } else {
            l.y.x - self.scroll_to + l.h.x / 2.
        };
        let end = self.left() - 14.;
        let (x, y) = position.unwrap_or((end - menu::WIDTH, mid - 35.));
        menu.from = position.or(Some((end - 60., mid)));
        menu.x = x.clamp(10., self.width() - menu::WIDTH - 10.);
        menu.y = y.clamp(9., 430. - menu.height());
        self.expand();
        self.exiting = None;
        self.menu = Some(menu)
    }
    /// The same menu, opened from its button in the foot.
    pub fn show_actions(&mut self) {
        let button = (0..self.width() as i32 / 8)
            .map(|i| i as f32 * 8.)
            .rfind(|&x| self.hit(x, 461.) == Some(Hit::Actions));
        self.show_menu(button.map(|x| (x, 461.)))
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
        if self.missing(e) {
            return "Retry";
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
    /// The height of one result: a row, or a card on the Shelf.
    fn row_height(&self) -> f32 {
        if self.cards() {
            return self.card_height();
        }
        let compact = self.prefs.launcher_density == LauncherDensity::Compact;
        match (self.streamlined(), compact) {
            (true, false) => 40.,
            (true, true) => 32.,
            // Classic sets a path under each name.
            (false, false) => 44.,
            (false, true) => 34.,
        }
    }
    pub fn rows(&self) -> Vec<(usize, f32, bool)> {
        self.visible().map(|p| (p.i, p.y, p.head)).collect()
    }
    fn selected_top(&self) -> f32 {
        self.goal().y
    }
    fn follow_selection(&mut self) {
        let to = self.goal();
        let previous = self.scroll_to;
        // The first of a group is shown with its heading.
        let head = if self.streamlined() && !self.cards() {
            96.
        } else {
            92.
        };
        self.scroll_to = self
            .scroll_to
            .clamp((to.y + to.h - END).max(0.), (to.y - head).max(0.));
        if previous != self.scroll_to {
            self.scrollbar = 1.
        }
    }
    pub fn select(&mut self, i: usize) {
        self.status.clear();
        // A key held down asks for the next row before the plate has reached
        // this one. It then stays on the chosen row and never trails behind.
        let trailing = (self.plate.y.x - self.selected_top()).abs() > self.row_height() * 0.3
            || self.stepped.is_some_and(|t| t.elapsed() < HELD);
        self.stepped = Some(std::time::Instant::now());
        self.search
            .navigate(i as isize - self.search.index() as isize);
        self.follow_selection();
        if trailing {
            self.plate.seat(self.goal());
            self.scroll = Spring::new(self.scroll_to)
        }
        self.queue_icons()
    }
    pub fn wheel(&mut self, delta: f32) {
        if self.menu.is_some() || self.answer.is_some() || self.argument.is_some() {
            return;
        }
        let end = self
            .places()
            .last()
            .map_or(0., |p| (p.y + p.h - END).max(0.));
        self.scrollbar = 1.;
        self.scroll_to = (self.scroll_to - delta * self.row_height()).clamp(0., end);
        let selected = self.search.index();
        let visible = self
            .places()
            .filter(|p| p.y >= TOP + self.scroll_to && p.y + p.h <= END + self.scroll_to)
            .min_by_key(|p| selected.abs_diff(p.i));
        if let Some(p) = visible {
            self.search.navigate(p.i as isize - selected as isize)
        }
        self.queue_icons()
    }
    pub fn update(&mut self, dt: f32, reduce: bool) -> bool {
        let speed = self.prefs.animation_speed.factor();
        let pane = self.pane.x != 0.;
        let sliding = self.pane.step(0., 24. * speed, dt, reduce);
        let target = self.goal();
        if pane {
            // The plate keeps to the edge of the list as the pane moves it.
            self.plate.w = Spring::new(target.w)
        }
        self.scrollbar = if reduce {
            0.
        } else {
            (self.scrollbar - dt * 1.5).max(0.)
        };
        let instant = reduce || !self.prefs.fades;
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
        self.icon_elapsed = if instant || !self.prefs.icon_micro_animations || focus.is_none() {
            1.
        } else {
            (self.icon_elapsed + dt * speed).min(1.)
        };
        // A mark makes its gesture once for each visit of the pointer.
        let plays = self.prefs.icon_micro_animations && !instant && self.menu.is_none();
        let mark = match self.hover.target.filter(|_| plays) {
            Some(Hit::Input) => Some(Moving::Search),
            Some(Hit::Button(Action::Preferences)) => Some(Moving::Gear),
            _ => None,
        };
        if self.gesture.0 != mark {
            self.gesture = (mark, 0.)
        }
        let gesture = mark.is_some_and(|mark| {
            self.gesture.1 += dt * speed;
            self.gesture.1 < mark.length()
        });
        let give = if self.prefs.balanced_motion {
            0.99
        } else {
            0.86
        };
        let mut moving = gesture
            | sliding
            | (self.icon_elapsed < 1.)
            | self.reveal.fade(true, 0.18, 0.14, dt * speed, instant)
            | self.scroll.step(self.scroll_to, 43. * speed, dt, reduce)
            | self.plate.step(target, 38. * speed, give, dt, reduce)
            | self.light_stage(dt, reduce)
            | self.hover.update(dt, instant);
        moving |= self.open_to_fit(dt * speed, reduce);
        // Rows are in place as the panel first appears and only move after.
        moving |= self.settle(dt * speed, instant || self.reveal.x < 1.);
        // A newly chosen row's details seat themselves in the pane once.
        let shown = self
            .search
            .hits
            .get(self.search.index())
            .map(|h| h.id)
            .filter(|_| self.pane_share() > 0. && self.answer.is_none());
        if shown != self.detail_of {
            self.detail_of = shown;
            self.detail_in = Spring::default()
        }
        moving |= self.detail_in.fade(true, 0.2, 0.2, dt, instant);
        if self.answer.is_some() {
            moving |= self.result_in.fade(true, 0.15, 0.1, dt * speed, instant);
        }
        for (s, v) in self.knobs.iter_mut().zip(&self.states) {
            moving |= s.step(if v == "On" { 1. } else { 0. }, 44., dt, reduce)
        }
        moving |= keys::step(dt * speed, instant);
        moving |= self.step_deck(dt * speed, instant);
        if let Some(m) = &mut self.menu {
            m.pressed = match self.pressed {
                Some(Hit::Menu(i)) => Some(i),
                _ => None,
            };
            moving |= m.update(dt * speed, instant)
        }
        if let Some(m) = &mut self.exiting {
            if m.leave(dt * speed, instant) {
                moving = true
            } else {
                self.exiting = None
            }
        }
        if self.searching_files() {
            let frozen = instant
                || self.prefs.signal_mode == SignalMode::Still
                || !self.prefs.icon_micro_animations;
            self.file_elapsed = if frozen {
                -1.
            } else {
                self.file_elapsed.max(0.) + dt
            };
            moving |= !frozen;
        } else {
            self.file_elapsed = 0.
        }
        moving || self.scrollbar > 0.
    }
    /// Run only during the current request. A short grace period keeps
    /// cached lookups from flashing a spinner for a single frame.
    fn searching_files(&self) -> bool {
        self.files
            .as_ref()
            .is_some_and(|w| w.searching(self.search.generation))
    }
    fn show_activity(&self) -> bool {
        !(0.0..0.08).contains(&self.file_elapsed)
    }
    fn has_file(&self) -> bool {
        self.selected().is_some_and(|e| self.file_actions(e)) && self.answer.is_none()
    }
    fn search_progress(&self, c: &Canvas, p: Palette, x: f32, w: f32) -> bool {
        if !self.show_activity() {
            if self.search.file_count() == platform_win::files::HIT_LIMIT && !self.searching_files()
            {
                let count = platform_win::files::HIT_LIMIT;
                let limit = if w < 205. {
                    format!("{count} files")
                } else {
                    format!("First {count} files  ·  Type more to narrow")
                };
                c.text(&limit, x, 461., w, 12., 0, p.secondary_ink());
                return true;
            }
            return false;
        }
        let text = if w < 130. {
            "Searching…"
        } else {
            "Searching files…"
        };
        let ink = p.secondary_ink();
        let style = SignalStyle::from_prefs(&self.prefs, self.hue);
        if self.streamlined() && style.enabled {
            // The mark in the field is already the light that says so.
            c.text(text, x, 461., w, 12.5, 0, ink);
            return true;
        }
        if style.enabled {
            if self.search.hits.is_empty() {
                // The empty result pane already carries the larger scanning light.
                return true;
            }
            c.signal(
                x,
                451.,
                20.,
                Signal::Searching,
                (self.file_elapsed >= 0.)
                    .then_some(self.file_elapsed * self.prefs.animation_speed.factor()),
                0.,
                style,
            );
            c.text(text, x + 27., 461., w - 27., 12., 1, ink);
            return true;
        }
        let phase = self.file_elapsed.max(0.) * self.prefs.animation_speed.factor();
        let amp = if self.file_elapsed < 0. || !self.prefs.icon_micro_animations {
            0.
        } else {
            0.65 + 0.35 * (phase * 5.).sin()
        };
        c.suite_pose(2, x, 451., 20., amp, phase, 1.);
        c.text(text, x + 27., 461., w - 27., 12., 1, ink);
        true
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let width = self.width();
        let left = self.left();
        let inside =
            |l: f32, t: f32, w: f32, h: f32| (l..l + w).contains(&x) && (t..t + h).contains(&y);
        if let Some(m) = &self.menu {
            return m.hit(x, y).map(Hit::Menu);
        }
        // Below the field only what the panel has uncovered can be pressed,
        // and nothing while the preview pane is still on its way.
        if y >= FIELD && (self.collapsed() || y >= self.height() || self.pane.x != 0.) {
            return None;
        }
        // What is looked into lies over the results and the pane.
        if self.is_looked_into() && (FIELD..439.).contains(&y) {
            return self.look_hit(x, y);
        }
        let stream = self.streamlined();
        if self.preview
            && inside(left - 5., 65., 10., 374.)
            && self.pinning.is_none()
            && !self.full_answer()
            && (self.answer.is_some() || self.selected().is_some())
        {
            return Some(Hit::Divider);
        }
        if stream && self.has_filters() {
            if inside(
                self.filters_left(),
                15.,
                width - self.filters_left() - 16.,
                34.,
            ) {
                return Some(Hit::Categories);
            }
        } else if inside(width - 73., 15., 57., 34.) {
            return Some(Hit::Esc);
        }
        if self.has_filters() && !stream {
            for (i, &(group, ..)) in FILTERS.iter().enumerate() {
                if inside(
                    self.filters_left() + i as f32 * FILTER_STEP,
                    14.,
                    FILTER_STEP,
                    36.,
                ) {
                    return Some(Hit::Filter(group));
                }
            }
        }
        if self.clear_visible() && inside(self.filters_left() - 36., 14., 34., 36.) {
            return Some(Hit::ClearQuery);
        }
        if inside(14., 8., self.input_right() - 14., 48.) {
            return Some(Hit::Input);
        }
        if stream && y >= 439. {
            return if (445. ..478.).contains(&y) {
                self.foot_hit(x)
            } else {
                None
            };
        }
        if !stream && inside(12., 446., 130., 31.) {
            return Some(Hit::Button(Action::Preferences));
        }
        for (hit, dx, w) in FOOT {
            if hit == Hit::Tab && self.has_file() {
                continue;
            }
            // Picking for the Dock offers Enter alone.
            if (self.answer.is_some() || self.selected().is_some() || hit == Hit::Preview)
                && (self.pinning.is_none() || hit == Hit::Enter)
                && inside(width - 457. + dx, 445., w, 33.)
            {
                return Some(hit);
            }
        }
        if let Some(a) = &self.answer {
            if self.full_answer() {
                return self.result_hit(x, y);
            }
            if inside(14., 106., left - 28., 77.) {
                return Some(Hit::Answer);
            }
            if self.preview {
                let left = self.control_origin();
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
        if inside(0., TOP, left - 5., END - TOP) {
            if let Some(at) = self.place_at(x, y) {
                let e = self.search.entry(self.search.hits[at.i].id)?;
                let pressed = if stream {
                    self.on_switch(&at, x, y)
                } else {
                    inside(self.switch_left() - 7., at.y + at.h / 2. - 17., 90., 34.)
                };
                return Some(if pressed && self.switch(e).is_some() {
                    Hit::Toggle(at.i)
                } else {
                    Hit::Row(at.i)
                });
            }
        }
        if self.preview {
            let e = self.selected()?;
            let left = self.control_origin();
            if let Some(a) = self.artifact(e) {
                for (act, _, dx, w) in artifact_buttons(a.kind) {
                    if inside(left + dx, 366., *w, 38.) {
                        return Some(Hit::Button(*act));
                    }
                }
            } else if self.file_actions(e) {
                if self.prefs.preview_paths
                    && inside(self.left() + 17., 242.5, width - self.left() - 34., 35.)
                {
                    return Some(Hit::Button(Action::Path));
                }
                if inside(left + 60., 366., 112., 38.) {
                    return Some(Hit::Button(Action::Primary));
                }
                if inside(left + 180., 366., 150., 38.) {
                    return Some(Hit::Button(Action::Location));
                }
            } else if self.app(e).is_some() {
                for (a, dx, w) in BUTTONS {
                    if inside(left + dx, 366., w, 38.) {
                        return Some(Hit::Button(a));
                    }
                }
                if self.prefs.preview_paths
                    && inside(self.left() + 17., 242., width - self.left() - 34., 35.)
                {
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
    /// What the empty field asks for.
    fn placeholder(&self) -> &'static str {
        if self.pinning.is_some() {
            return "Find an app or folder";
        }
        match self.category {
            SearchCategory::All => "Search apps, files or actions",
            SearchCategory::Apps => "Find an app",
            SearchCategory::Files => "Find files and folders",
            SearchCategory::Actions => "Find an action or control",
            SearchCategory::Settings => "Find a Windows setting",
            SearchCategory::Shelf => "Search your Shelf",
        }
    }
    /// What a target of `hit` is called and the keys that do the same, for
    /// a screen reader. A row and a menu's line say their own names.
    pub fn target_words(&self, hit: Hit) -> (String, &'static str) {
        let (name, keys) = match hit {
            Hit::Input => (self.placeholder(), ""),
            Hit::ClearQuery => ("Clear", ""),
            Hit::Filter(group) => (
                streamlined::category_name(group),
                FILTERS
                    .iter()
                    .find(|f| f.0 == group)
                    .and_then(|f| f.2.split_once("  "))
                    .map_or("", |f| f.1),
            ),
            Hit::Categories => ("Filter results", "Ctrl /"),
            Hit::Esc => ("Close", "Esc"),
            Hit::Tab => (self.tab_word(), "Tab"),
            Hit::Actions => ("Actions", "Ctrl K"),
            Hit::Preview if self.preview => ("Hide preview", "Ctrl P"),
            Hit::Preview => ("Show preview", "Ctrl P"),
            Hit::Enter => (self.primary(), "Enter"),
            Hit::Button(action) => self.button_words(action),
            Hit::Answer => (
                self.answer.as_ref().map_or("", |a| a.text.as_str()),
                "Enter",
            ),
            Hit::Look(on) => return self.look_words(on),
            Hit::Row(_) | Hit::Toggle(_) | Hit::PreviewToggle | Hit::Divider | Hit::Menu(_) => {
                ("", "")
            }
        };
        (name.into(), keys)
    }
    fn button_words(&self, action: Action) -> (&'static str, &'static str) {
        let kind = self
            .selected()
            .and_then(|e| self.artifact(e))
            .map(|a| a.kind);
        let under = kind.and_then(|k| artifact_buttons(k).iter().find(|b| b.0 == action));
        if let Some(button) = under.filter(|_| self.answer.is_none()) {
            return (button.1, "");
        }
        match action {
            Action::Preferences => ("Settings", "Ctrl ,"),
            Action::Primary => (self.primary(), "Enter"),
            Action::New => ("New Window", "Ctrl Enter"),
            Action::Pin if self.selected().is_some_and(|e| self.pinned(e)) => ("Pinned", ""),
            Action::Pin => ("Pin to Dock", ""),
            Action::Path => ("Copy Path", "Ctrl Shift C"),
            Action::Location if self.looks => ("Show in folder", "Ctrl Enter"),
            Action::Location => ("Show in folder", ""),
            Action::Settings => ("Open Settings", ""),
            Action::Hex => ("Copy HEX", ""),
            Action::Rgb => ("Copy RGB", ""),
            Action::Hsl => ("Copy HSL", ""),
            other => streamlined::action_words(other),
        }
    }
    fn switch(&self, e: &Entry) -> Option<usize> {
        control(e)
            .filter(|&i| matches!(i, 0..=2 | 10) && matches!(self.states[i].as_str(), "On" | "Off"))
    }
    /// Where a row's switch and its word start in Classic, which keeps the
    /// room of its Enter mark after them.
    fn switch_left(&self) -> f32 {
        self.left() - 139.
    }
    fn switch_view(&self, c: &Canvas, i: usize, x: f32, y: f32, hit: Hit) {
        let t = self.knobs[i].x;
        let hot = self.hover.amount(hit);
        c.wash(x - 7., y - 17., 90., 34., 8., hot);
        c.text(&self.states[i], x + 2., y - 0.5, 28., 12., 1, LIGHT);
        c.switch(
            x + 38.,
            y - 9.5,
            t,
            hot > 0.5,
            self.pressed == Some(hit),
            self.hue,
        )
    }
    pub fn state(&self, e: &Entry) -> String {
        if let Some(d) = self.direct(e) {
            return d.detail();
        }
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
    fn icon(&self, c: &Canvas, e: &Entry, (x, y, w): (f32, f32, f32), sheen: f32, p: Palette) {
        if let Some(d) = self.direct(e) {
            if d.web() {
                return c.meridian_globe(x, y, w, 0.6, self.hue);
            }
            return c.glyph(
                if d.folder() {
                    Glyph::Folder
                } else {
                    Glyph::File
                },
                x,
                y,
                w,
                self.hue,
            );
        }
        let amp = (std::f32::consts::PI * sheen).sin().max(0.);
        if self
            .artifact(e)
            .is_some_and(|a| a.kind == artifacts::Kind::Clip)
        {
            return c.suite_pose(7, x, y, w, amp, sheen, 1.);
        }
        if let Some(img) = self
            .app(e)
            .and_then(|a| self.icons.as_ref()?.images.get(&a.id))
            .or_else(|| self.icons.as_ref()?.images.get(e.target.as_ref()))
        {
            c.image_arc(img, x, y, w, w);
            return;
        }
        if e.kind == Kind::Command && e.target.as_ref() != "uuid" {
            let tool = |glyph| {
                let lift = amp
                    * w
                    * if self.prefs.balanced_motion {
                        0.018
                    } else {
                        0.035
                    };
                c.widget_icon(glyph, x - lift, y - lift * 1.4, w + lift * 2., p, false)
            };
            match e.target.as_ref() {
                "dispatch-claude" => return c.brand(Brand::Claude, x, y, w),
                "dispatch-codex" => return c.brand(Brand::Codex, x, y, w),
                "dispatch" => return c.brand(self.prefs.default_agent_harness.into(), x, y, w),
                "answers" => return tool(Glyph::Reply),
                "memories" => return tool(Glyph::Memory),
                "sablefiles" => return tool(Glyph::FolderOpen),
                "captures" => return tool(Glyph::Camera),
                "circle" => return tool(Glyph::Lasso),
                "ocr" => return tool(Glyph::TextScan),
                "recordregion" => return tool(Glyph::Video),
                "hub" => return tool(Glyph::Hub),
                "editclip" => return tool(Glyph::Pencil),
                _ => (),
            }
            c.suite_pose(
                match e.target.as_ref() {
                    "dictate" => 0,
                    "shelf" => 7,
                    "web" => 2,
                    "ask" | ASK => 8,
                    "voiceweb" => 9,
                    "record" => 10,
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
        let g = match self.artifact(e) {
            Some(a) => crate::shelf::glyph(a.kind),
            None => symbol(e),
        };
        c.widget_icon(g, x, y, w, p, false)
    }
    /// The preview pane for something on the Shelf: its picture or the
    /// start of its text, what it is and when it was made, and what can be
    /// done with it.
    fn artifact_detail(&self, c: &Canvas, a: &artifacts::Artifact, p: Palette) {
        use artifacts::Kind as Made;
        let x = self.divider();
        let w = WIDE - x;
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
                c.rounded_image_arc(img, px, py, pw, ph, 5., false);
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
            self.preview_light(c, mid, 127., 72., self.hue);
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
                c.widget_icon(crate::shelf::glyph(a.kind), mid - 36., 91., 72., p, false)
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
            self.preview_row(c, i, label, value, false);
        }
        for (act, label, dx, bw) in artifact_buttons(a.kind) {
            self.button(c, self.control_origin() + dx, *bw, *act, label)
        }
    }
    /// Caret opacity for the current blink phase (1.0 during the solid hold
    /// and top plateau of the cosine wave).
    pub fn caret_alpha(&self) -> f32 {
        if self.blink < 0.5 {
            1.
        } else {
            (0.5 + 0.73 * ((self.blink - 0.5) * std::f32::consts::TAU).cos()).clamp(0., 1.)
        }
    }
    fn draw_caret(&self, c: &Canvas, x: f32, hue: u32) {
        let alpha = self.caret_alpha();
        let at = x + c.renderer().caret_x(&self.query, self.cursor);
        c.glow(at + 1., 31.5, 7., 16., hue, 0.3 * alpha);
        c.fill(at, 19., 2., 25., 1., PEARL, alpha)
    }
    /// Whether the caret can be seen in the field.
    fn has_caret(&self) -> bool {
        self.argument.is_none() && self.selection().is_none()
    }
    /// Seconds to the caret's next step. Its light holds at both ends of a
    /// breath, for a quarter of it each, and owes nothing there. In between
    /// it goes with the frames, or slower where all of Search is drawn for it.
    pub fn caret_wait(&self, r: &Renderer) -> f64 {
        // The share of a breath in which `caret_alpha` leaves full light.
        const HOLD: f64 = 0.1299;
        if !self.has_caret() {
            return 0.5;
        }
        let at = f64::from(self.blink) - 0.5;
        let half = at.max(0.) % 0.5;
        if half < HOLD {
            HOLD - at.min(half)
        } else if half > 0.5 - HOLD {
            0.5 + HOLD - half
        } else if self.caret_box(r).is_some() {
            crate::native::frame_interval(false)
        } else {
            1. / 24.
        }
    }
    /// The part of the window the caret breathes in. None where a menu lies
    /// over it or casts a shadow on it, and where there is no caret.
    pub fn caret_box(&self, r: &Renderer) -> Option<(f32, f32, f32, f32)> {
        const SHADOW: f32 = 48.;
        let x = 52. - self.input_shift(r) + r.caret_x(&self.query, self.cursor);
        let (y, w, h) = (14., 20., 36.);
        let menus = [&self.menu, &self.exiting].into_iter().flatten();
        let covered = menus.map(|m| m.outline().bounds()).any(|b| {
            (b.0 - SHADOW..b.0 + b.2 + SHADOW + w).contains(&(x + w))
                && (b.1 - SHADOW..b.1 + b.3 + SHADOW + h).contains(&(y + h))
        });
        (self.has_caret() && !covered).then(|| (self.inset() + x, 20. + y, w, h))
    }
    /// The caret alone, over all that `draw_still` drew.
    pub fn draw_breath(&self, c: &Canvas, p: Palette) {
        if self.has_caret() {
            c.local(self.inset(), 20., 1., || {
                let _ink = c.pale_scope(reading(p).light);
                c.clip(57., 10., self.input_right() - 57., 44., || {
                    let x = 60. - self.input_shift(c.renderer());
                    self.draw_caret(c, x, self.hue)
                })
            })
        }
    }
    pub fn draw(&self, c: &Canvas, p: Palette) {
        self.paint(c, p, true)
    }
    /// All but the caret.
    pub fn draw_still(&self, c: &Canvas, p: Palette) {
        self.paint(c, p, false)
    }
    fn paint(&self, c: &Canvas, p: Palette, caret: bool) {
        let p = reading(p);
        c.local(self.inset(), 20., 1., || {
            c.ground((self.width(), self.height(), p), |c, (width, height, p)| {
                c.panel(0., 0., width, height, 24., p);
                Self::draw_shine(c, width, height, p)
            });
            self.draw_parts(c, p, caret)
        })
    }
    /// What stands on the panel, from its own corner.
    fn draw_content(&self, c: &Canvas, p: Palette) {
        Self::draw_shine(c, self.width(), self.height(), p);
        self.draw_parts(c, p, true)
    }
    /// Light falls on the surface from above the search field.
    fn draw_shine(c: &Canvas, width: f32, height: f32, p: Palette) {
        let _ink = c.pale_scope(p.light);
        c.radial(
            0.,
            0.,
            width,
            height,
            24.,
            (width / 2., 0.),
            (width * 0.62, 190.),
            &[(0., WHITE, 0.055), (1., WHITE, 0.)],
            if p.focus { 0.25 } else { 1. },
        )
    }
    fn draw_parts(&self, c: &Canvas, p: Palette, caret: bool) {
        let (width, height) = (self.width(), self.height());
        let _ink = c.pale_scope(p.light);
        self.field(c, p, caret);
        let open = self.uncovered();
        if open >= 1. {
            self.draw_results(c, p);
            self.footer(c, p)
        } else if open > 0. {
            // The panel is on its way: the list is uncovered from the
            // top and the footer rides on the lower edge, never over it.
            let foot = (height - HEIGHT + 439.).max(FIELD);
            c.fade(open, || {
                c.clip(0., FIELD, width, foot - FIELD, || self.draw_results(c, p));
                c.clip(0., foot, width, height - foot, || {
                    c.local(0., height - HEIGHT, 1., || self.footer(c, p))
                })
            })
        }
        if let Some(menu) = self.menu.as_ref().or(self.exiting.as_ref()) {
            menu.draw_accent(c, self.hue)
        }
    }
    /// The mark at the start of the field. While files stream in, the light
    /// that says so takes its place.
    fn field_mark(&self, c: &Canvas, p: Palette) {
        let style = SignalStyle::from_prefs(&self.prefs, self.hue);
        if self.show_activity() && style.enabled {
            let phase = self.file_elapsed * self.prefs.animation_speed.factor();
            let phase = (self.file_elapsed >= 0.).then_some(phase);
            return c.signal(23., 20., 24., Signal::Searching, phase, 0., style);
        }
        self.gesturing(c, Moving::Search, (24., 21.), 22., p.secondary_ink(), p)
    }
    /// A mark that makes its gesture under the pointer.
    fn gesturing(&self, c: &Canvas, mark: Moving, at: (f32, f32), size: f32, ink: u32, p: Palette) {
        let manner = Manner::new(&p, &self.prefs, false);
        let elapsed = if self.gesture.0 == Some(mark) {
            self.gesture.1
        } else {
            0.
        };
        c.moving(mark, manner.hover(mark, elapsed), at, size, ink, manner)
    }
    /// The query, its caret and what stands at the end of its line.
    fn field(&self, c: &Canvas, p: Palette, caret: bool) {
        let stream = self.streamlined();
        let secondary = p.secondary_ink();
        let width = self.width();
        let hue = self.hue;
        if (!stream && !p.focus) || p.contrast {
            c.fill(9., 8., width - 18., 48., 16., WHITE, 0.052);
            c.ring(9., 8., width - 18., 48., 16., WHITE, 0.08, c.px);
        }
        self.field_mark(c, p);
        let focused = self.argument.is_none();
        let offset = if focused {
            self.input_shift(c.renderer())
        } else {
            0.
        };
        if focused && !p.focus && !stream {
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
        if self.pinning.is_some() {
            let chip = PIN_CHIP_WIDTH;
            let x = width - 83. - chip;
            c.fill(x, 19., chip, 26., c.pill(26.), hue, 0.16);
            c.ring(x, 19., chip, 26., c.pill(26.), hue, 0.5, c.px);
            c.text_center("Pin to Dock", x, 32., chip, 11.5, 1, WHITE)
        }
        if self.has_filters() && stream {
            self.picker(c, p)
        } else if self.has_filters() {
            let start = self.filters_left();
            c.fill(start - 2., 20., c.px, 24., 0., WHITE, 0.12);
            for (i, &(category, glyph, ..)) in FILTERS.iter().enumerate() {
                let x = start + i as f32 * FILTER_STEP + 2.;
                let on = category == self.category;
                let r = c.pill(31.);
                if on {
                    c.fill(x, 16., 31., 32., r, WHITE, 0.13);
                    c.ring(
                        x,
                        16.,
                        31.,
                        32.,
                        r,
                        WHITE,
                        if p.contrast { 0.55 } else { 0.16 },
                        c.px,
                    );
                }
                let hit = Hit::Filter(category);
                c.wash(
                    x,
                    16.,
                    31.,
                    32.,
                    r,
                    self.hover.amount(hit) + f32::from(self.pressed == Some(hit)),
                );
                c.glyph(glyph, x + 6.5, 23., 18., if on { WHITE } else { secondary });
                if on {
                    c.fill(x + 11., 43., 9., 2., 1., hue, 1.)
                }
            }
        }
        if self.clear_visible() {
            let x = self.filters_left() - 20.;
            c.dot(
                x,
                32.,
                9.,
                WHITE,
                0.10 + 0.10 * self.hover.amount(Hit::ClearQuery),
            );
            c.glyph(Glyph::Close, x - 6., 26., 12., secondary);
        }
        c.clip(57., 10., self.input_right() - 57., 44., || {
            let x = 60. - offset;
            if let Some((a, b)) = self.selection() {
                let start = c.renderer().caret_x(&self.query, a);
                let w = c.renderer().caret_x(&self.query, b) - start;
                let x = x + start;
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
                    self.placeholder(),
                    66.,
                    31.,
                    width - 160.,
                    21.,
                    0,
                    secondary,
                )
            } else {
                c.text(&self.query, x, 31., render::INPUT_WIDTH, 21., 0, WHITE)
            }
            if caret && self.has_caret() {
                self.draw_caret(c, x, hue)
            }
        });
        if let Some(arg) = &self.argument {
            let hint = if self.selected().is_some_and(|e| e.target.as_ref() == "web")
                && !self.aliasing
            {
                "Search web"
            } else if self.selected().is_some_and(|e| e.target.as_ref() == ASK) && !self.aliasing {
                "Ask Sable"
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
        if !stream || !self.has_filters() {
            c.wash(width - 73., 15., 57., 34., 9., self.hover.amount(Hit::Esc));
            keycaps(c, width - 28., 22., "Esc");
        }
    }
    /// A light that travels under the field while files stream in. In
    /// Dither it is a run of points on a fixed grid, each lit as it passes.
    fn stream_light(&self, c: &Canvas) {
        let span = self.width() - 40.;
        let pace = if self.prefs.balanced_motion {
            1.7
        } else {
            3.35
        };
        let t = if self.file_elapsed < 0. {
            0.5
        } else {
            0.5 - 0.5 * (self.file_elapsed * pace).cos()
        };
        let (from, reach) = (20. + t * span * 0.64, span * 0.36);
        if self.prefs.dither() <= 0. {
            let core = mix(self.hue, WHITE, 0.35);
            return c.linear(
                from,
                c.snap(64.) - c.px.min(0.5),
                reach,
                1.5,
                0.,
                true,
                &[(0., self.hue, 0.), (0.5, core, 0.95), (1., self.hue, 0.)],
            );
        }
        let pitch = c.snap(4.).max(3. * c.px);
        let side = c.snap(1.5).max(c.px);
        let first = ((from - 20.) / pitch).ceil() as i32;
        for i in first..first + (reach / pitch) as i32 {
            let x = 20. + i as f32 * pitch;
            let near = 1. - ((x - from) / reach * 2. - 1.).abs();
            c.fill(c.snap(x), c.snap(63.5), side, side, 0., self.hue, near)
        }
    }
    /// How much of a row shows inside the list. Rows under the field or the
    /// footer dissolve there, so none is cut through its name.
    fn edge(&self, y: f32, h: f32) -> f32 {
        let inside = ((END - y) / h).min((y + h - TOP) / h).clamp(0., 1.);
        inside * inside * (3. - 2. * inside)
    }
    /// How much of the list has come out from under the field.
    fn uncovered(&self) -> f32 {
        self.grow.x.clamp(0., 1.) * self.unfolded()
    }
    /// Everything between the field and the footer.
    fn body(&self, c: &Canvas, p: Palette) {
        let stream = self.streamlined();
        let secondary = p.secondary_ink();
        let width = self.width();
        let hue = self.hue;
        c.fill(20., 64., width - 40., c.px, 0., WHITE, 0.085);
        // Stay visible when a temporary footer message replaces the label.
        if self.show_activity() {
            self.stream_light(c)
        }
        let left = self.left();
        let chosen = self.answer.is_some() || self.selected().is_some();
        let share = self.pane_share();
        if share > 0. && !self.full_answer() && chosen {
            // The pane is part of the panel: it stands at the end of the
            // list, and the panel uncovers it as it grows.
            c.clip(left, TOP, width - left, END - TOP, || {
                c.local(left - self.divider(), 0., 1., || self.pane(c, p, share))
            });
            let over = if self.resizing.is_some() {
                1.
            } else {
                self.hover.amount(Hit::Divider)
            };
            c.fill(left - 1., 235., 2. + over, 30., 1.5, WHITE, 0.38 * over)
        }
        if let Some(answer) = &self.answer {
            if self.full_answer() {
                let a = self.result_in.x;
                c.fade(0.68 + 0.32 * a, || {
                    c.local(0., 4. * (1. - a), 1., || self.result(c, answer, p))
                })
            } else {
                self.answer_view(c, answer)
            }
        } else if self.search.hits.is_empty()
            && self.category == SearchCategory::Shelf
            && self.query.is_empty()
            && self.search.shelf_type.is_none()
        {
            self.empty_shelf(c, p)
        } else if self.search.hits.is_empty() {
            let (title, hint, glyph) = match self.category {
                SearchCategory::Shelf if self.query.is_empty() => (
                    "Nothing of this kind yet",
                    "Press Esc to see the whole Shelf.",
                    Glyph::Shelf,
                ),
                SearchCategory::Files if self.query.trim().is_empty() => (
                    "Find a file",
                    "Type a name to search your chosen folders.",
                    Glyph::Folder,
                ),
                SearchCategory::Files | SearchCategory::All if self.searching_files() => (
                    "Searching files…",
                    "Looking in the folders you chose in Search & Scope.",
                    Glyph::Search,
                ),
                SearchCategory::All => (
                    "No matches",
                    "Try another name or a shorter query.",
                    Glyph::Search,
                ),
                _ => (
                    "No matches in this category",
                    "Press Esc to search everywhere with the same text.",
                    Glyph::Search,
                ),
            };
            let style = SignalStyle::from_prefs(&self.prefs, hue);
            if self.show_activity() && self.searching_files() && style.enabled {
                c.signal(
                    width / 2. - 22.,
                    184.,
                    44.,
                    Signal::Searching,
                    (self.file_elapsed >= 0.)
                        .then_some(self.file_elapsed * self.prefs.animation_speed.factor()),
                    0.,
                    style,
                );
            } else {
                c.widget_icon(glyph, width / 2. - 20., 186., 40., p, false);
            }
            c.halftone(40., 318., width - 80., 88., hue, self.prefs.dither());
            c.text_center(title, 20., 252., width - 40., 17., 1, WHITE);
            c.text_center(hint, 20., 278., width - 40., 13., 0, secondary);
        } else {
            let open = self.uncovered();
            c.clip(0., TOP, left, END - TOP, || {
                if self.cards() {
                    return self.draw_cards(c, p);
                }
                self.draw_light(c, p);
                if stream {
                    self.draw_list(c, p, open)
                } else {
                    self.classic_list(c, p, open)
                }
                if self.scrollbar > 0. {
                    let total = self.places().last().map_or(0., |p| p.y + p.h - TOP);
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
            })
        }
    }
    /// The preview pane: an inset plate, concentric with the panel, and what
    /// is chosen on it. It is `share` of the way open.
    /// The ground that is read on: that of the pane, and of what is looked at.
    fn well(&self, c: &Canvas, p: Palette, x: f32, w: f32) {
        let r = concentric(24., 10.);
        let (ground, alpha) = match (p.focus, p.glass) {
            (true, _) => (WHITE, 0.035),
            (_, true) => (0x060607, 0.2),
            _ => (0x060607, 0.5),
        };
        c.fill(x, 72., w, 360., r, ground, alpha);
        if !p.focus || p.contrast {
            let line = if p.contrast { 0.45 } else { 0.07 };
            c.ring(x, 72., w, 360., r, WHITE, line, c.px)
        }
    }
    fn pane(&self, c: &Canvas, p: Palette, share: f32) {
        let (x, w) = (self.divider() + 2., WIDE - self.divider() - 12.);
        self.well(c, p, x, w);
        if let Some(answer) = &self.answer {
            return c.fade(share, || self.answer_pane(c, answer));
        }
        if let Some(e) = self.selected() {
            // A touch small and clear at first, then in place.
            let a = self.detail_in.x;
            let k = 0.985 + 0.015 * a;
            c.fade(a * share, || {
                c.stretch(x + w / 2., 252., k, k, || self.detail(c, e, p))
            })
        }
    }
    fn footer(&self, c: &Canvas, p: Palette) {
        c.fill(20., 439., self.width() - 40., c.px, 0., WHITE, 0.1);
        if self.streamlined() {
            self.foot(c, p)
        } else {
            self.classic_foot(c, p)
        }
    }
    fn classic_foot(&self, c: &Canvas, p: Palette) {
        let secondary = p.secondary_ink();
        let width = self.width();
        c.fill(12., 446., 130., 31., c.pill(31.), WHITE, 0.045);
        c.ring(12., 446., 130., 31., c.pill(31.), WHITE, 0.07, c.px);
        c.wash(
            12.,
            446.,
            130.,
            31.,
            c.pill(31.),
            self.hover.amount(Hit::Button(Action::Preferences)),
        );
        c.glyph(Glyph::Gear, 20., 452.5, 18., WHITE);
        c.text("Settings", 44., 461., 90., 12., 1, WHITE);
        let filter_hint = FILTERS
            .iter()
            .find(|(group, ..)| self.hover.target == Some(Hit::Filter(*group)));
        let available = width - 611. + if self.has_file() { 117. } else { 0. };
        if let Some((_, _, hint)) = filter_hint {
            c.text(hint, 152., 461., width - 612., 11.5, 1, WHITE);
        } else if self.status.is_empty() && self.search_progress(c, p, 153., available) {
            // The activity label takes the place of a provisional count.
        } else if self.status.is_empty() {
            let count = self.search.hits.len();
            let label = if self.answer.is_some() {
                "Result".into()
            } else if count == 1 {
                "1 item".into()
            } else {
                format!("{count} items")
            };
            c.text(&label, 153., 461., width - 617., 12., 0, secondary);
        } else if self.preview {
            c.text(&self.status, 153., 461., width - 617., 12., 0, LIGHT)
        } else {
            // A dark chip on any material, with its own pale ink.
            c.inked(false, || {
                c.panel(20., 393., 270., 36., 12., POPUP);
                c.text(&self.status, 33., 411., 244., 12., 1, WHITE)
            })
        }
        let empty = self.selected().is_none() && self.answer.is_none();
        for (hit, dx, w) in FOOT {
            if (empty && hit != Hit::Preview) || (hit == Hit::Tab && self.has_file()) {
                continue;
            }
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
        for (k, title, advance) in [
            ("Tab", self.tab_word(), 117.),
            ("Ctrl K", "Actions", 109.),
            ("Ctrl P", "Preview", 110.),
            ("Enter", self.primary(), 110.),
        ] {
            // Picking for the Dock takes Enter alone.
            if (!empty || k == "Ctrl P")
                && (!picking || k == "Enter")
                && (k != "Tab" || !self.has_file())
            {
                // The caps end where the name begins, whatever they
                // measure, so the four names keep even gaps.
                let from = keycaps(c, x + key_room(k), 451., k);
                debug_assert!(from > x - 6.);
                c.text(
                    title,
                    x + key_room(k) + 7.,
                    461.,
                    advance - key_room(k) - 8.,
                    11.5,
                    1,
                    if k == "Enter" { WHITE } else { secondary },
                )
            }
            x += advance
        }
    }
    fn preview_light(&self, c: &Canvas, mid: f32, y: f32, size: f32, icon: u32) {
        use platform_win::preferences::PreviewLight::*;
        let color = match self.prefs.preview_light {
            Off => return,
            Icon => icon,
            Accent => self.hue,
            Neutral => WHITE,
        };
        let power = self.prefs.preview_intensity as f32 / 100.;
        if power > 0. {
            let alpha = power * if color == WHITE { 0.32 } else { 0.68 };
            c.glow(mid, y + size * 0.05, size * 1.45, size * 0.96, color, alpha);
            // The same light on the ground the artwork stands on: a pool of
            // points in Dither, a soft one elsewhere.
            let foot = y + size * 0.5;
            let dither = self.prefs.dither();
            if dither > 0. {
                let (w, h) = (size * 3., 15.);
                c.dither_fade(
                    mid - w / 2.,
                    foot - h + 4.,
                    w,
                    h,
                    color,
                    dither * alpha * 2.2,
                )
            } else {
                c.glow(mid, foot, size * 0.62, 6., color, (alpha * 1.6).min(0.6))
            }
        }
    }
    fn preview_row(&self, c: &Canvas, index: usize, label: &str, value: &str, copy: bool) {
        use platform_win::preferences::PreviewRows::*;
        let x = self.divider() + 17.;
        let w = WIDE - self.divider() - 34.;
        let y = 260. + 35. * index as f32;
        match self.prefs.preview_rows {
            Tinted if index.is_multiple_of(2) => {
                c.fill(x, y - 16., w, 32., c.pill(23.), WHITE, 0.048)
            }
            Rules => c.fill(x + 9., y + 17., w - 18., c.px, 0., WHITE, 0.095),
            _ => (),
        }
        if copy {
            c.wash(
                x,
                y - 17.5,
                w,
                35.,
                c.pill(23.),
                self.hover.amount(Hit::Button(Action::Path)),
            );
            c.glyph(Glyph::Copy, x + w - 28., y - 8., 16., LIGHT);
        }
        let inset = if copy && self.destination.is_some() {
            52.
        } else {
            98.
        };
        c.text(label, x + 11., y, inset - 15., 12.5, 0, DIM);
        c.text_right(
            value,
            x + inset,
            y,
            w - inset - if copy { 39. } else { 11. },
            12.5,
            1,
            WHITE,
        );
    }
    fn detail(&self, c: &Canvas, e: &Entry, p: Palette) {
        if let Some(a) = self.artifact(e) {
            return self.artifact_detail(c, a, p);
        }
        let x = self.divider();
        let w = WIDE - x;
        let mid = x + w / 2.;
        let web = self.web_row && e.target.as_ref() == "web";
        let size = self.prefs.preview_icon_size as f32 * 1.12;
        let tint = self
            .icons
            .as_ref()
            .and_then(|icons| {
                let key = self.app(e).map_or(e.target.as_ref(), |app| app.id.as_str());
                icons.images.get(key)
            })
            .map_or(self.hue, |img| c.image_accent(img));
        let picture = self
            .shelf
            .file_picture
            .as_ref()
            .filter(|(path, _)| {
                self.prefs.preview_pictures
                    && e.kind == Kind::File
                    && path.as_str() == e.target.as_ref()
            })
            .map(|(_, img)| img);
        if let Some(file) = picture {
            let img = &file.image;
            let k = ((w - 44.) / img.width as f32).min(106. / img.height as f32);
            let (pw, ph) = (img.width as f32 * k, img.height as f32 * k);
            let (px, py) = (mid - pw / 2., 122. - ph / 2.);
            // The picture throws its own colour on the pane behind it.
            let power = self.prefs.preview_intensity as f32 / 100.;
            if self.prefs.preview_light != platform_win::preferences::PreviewLight::Off {
                let hue = c.image_accent(img);
                c.glow(mid, 126., pw * 0.72, ph * 0.8, hue, power * 0.8)
            }
            c.inked(false, || {
                c.shadow(px, py, pw, ph, 6., 8.);
                c.rounded_image_arc(img, px, py, pw, ph, 6., false);
                c.ring(px, py, pw, ph, 6., WHITE, 0.16, c.px);
            });
        } else {
            self.preview_light(c, mid, 122., size, tint);
            let (ix, iy) = (mid - size / 2., 122. - size / 2.);
            if web {
                c.meridian_globe(ix, iy, size, 0.6, self.hue)
            } else {
                self.icon(c, e, (ix, iy, size), self.sheen(self.search.index()), p)
            }
        }
        let chars = ((w - 145.) / 7.5) as usize;
        c.text_center(
            &short(&self.title(e), ((w - 36.) / 12.) as usize),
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
            let source = if a.source == "MSIX" {
                "Windows"
            } else {
                a.source
            };
            let row = if self.prefs.preview_paths {
                self.preview_row(
                    c,
                    0,
                    "Path",
                    &short(&a.target, chars.saturating_sub(5)),
                    true,
                );
                1
            } else {
                0
            };
            self.preview_row(c, row, "Source", source, false);
            self.preview_row(
                c,
                row + 1,
                "Launches",
                &self.search.visits(e.id).to_string(),
                false,
            );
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
                self.button(c, self.control_origin() + dx, bw, act, title);
            }
        } else if let Some(d) = self.direct(e) {
            c.text_center(
                &d.detail(),
                x + 12.,
                212.,
                w - 24.,
                12.,
                0,
                p.secondary_ink(),
            );
            if d.web() {
                self.button(c, mid - 95., 190., Action::Primary, "Open")
            } else {
                if self.prefs.preview_paths {
                    let path = if c.measure(&e.target, 12.5, 1) <= w - 126. {
                        e.target.to_string()
                    } else {
                        short(&e.target, chars.saturating_sub(5))
                    };
                    self.preview_row(c, 0, "Path", &path, true);
                }
                if let Some(img) = picture {
                    let (width, height) = img.original;
                    self.preview_row(c, 1, "Dimensions", &format!("{width} × {height}"), false)
                }
                self.button(c, mid - 135., 112., Action::Primary, self.primary());
                self.button(c, mid - 15., 150., Action::Location, "Show in folder")
            }
        } else if let Some(info) = e.file_info.as_deref() {
            let mut row = 0;
            let age = info.modified_ms.map(crate::shelf::age);
            let caption = if self.prefs.search_file_details {
                age.as_ref()
                    .map_or_else(String::new, |s| format!("Modified {s}"))
            } else {
                format!(
                    "{}  ·  {}",
                    file_type(e),
                    platform_win::files::size(info.bytes)
                )
            };
            c.text_center(&caption, x + 12., 212., w - 24., 12., 0, LIGHT);
            if self.prefs.preview_paths {
                self.preview_row(
                    c,
                    row,
                    "Location",
                    &short(&e.synonym, chars.saturating_sub(5)),
                    true,
                );
                row += 1;
            }
            if let Some(age) = age.filter(|_| !self.prefs.search_file_details) {
                self.preview_row(c, row, "Modified", &age, false);
                row += 1;
            }
            if let Some(img) = picture {
                let (width, height) = img.original;
                self.preview_row(c, row, "Dimensions", &format!("{width} × {height}"), false)
            }
            self.button(c, mid - 135., 112., Action::Primary, "Open");
            self.button(c, mid - 15., 150., Action::Location, "Show in folder")
        } else if web || e.kind == Kind::File {
            if web {
                self.preview_row(c, 0, "Opens in", "Default browser", false);
                self.preview_row(c, 1, "Query", &short(&self.query, chars), false);
            } else if let Some(file) = picture {
                let (width, height) = file.original;
                self.preview_row(c, 0, "Dimensions", &format!("{width} × {height}"), false);
                self.preview_row(c, 1, "Size", &file.size, false);
                if self.prefs.preview_paths {
                    self.preview_row(c, 2, "Location", &short(&description(e), chars), false);
                }
            } else {
                self.preview_row(c, 0, "Kind", &file_kind(&e.target), false);
                if self.prefs.preview_paths {
                    self.preview_row(c, 1, "Location", &short(&description(e), chars), false);
                    self.preview_row(c, 2, "Path", &short(&e.target, chars), false);
                }
            }
            let kind = file_kind(&e.target);
            let caption = if web {
                "Web search"
            } else if picture.is_some() {
                &kind
            } else {
                "File search"
            };
            c.text_center(caption, x + 12., 212., w - 24., 12., 0, DIM);
            self.button(c, mid - 95., 190., Action::Primary, "Open")
        } else if self.ask_row_is(e) {
            let about = self.about(e, false);
            c.text_center(&about, x + 12., 212., w - 24., 12., 0, DIM);
            // What is known here is done here, and a local model stays here.
            let local = self.prefs.voice_mode == VoiceMode::Local;
            let sent = if self.request || local {
                "Nothing"
            } else {
                "What you typed"
            };
            self.preview_row(c, 0, "Leaves this PC", sent, false);
            self.button(c, mid - 95., 190., Action::Primary, "Ask")
        } else {
            let state = self.state(e);
            let level = state.strip_suffix('%').and_then(|v| v.parse::<f32>().ok());
            if let Some(i) = self.switch(e) {
                self.switch_view(c, i, mid - 38., 228., Hit::PreviewToggle)
            } else if let Some(level) = level {
                // A level is read off its bar before its number.
                c.fill(mid - 90., 222., 180., 6., 3., WHITE, 0.12);
                let lit = (180. * level / 100.).clamp(6., 180.);
                c.fill(mid - 90., 222., lit, 6., 3., self.hue, 1.);
                c.text_center(&state, x, 243., w, 13., 1, WHITE)
            } else if state.is_empty() {
                let kind = match e.kind {
                    Kind::Command => "Sable command",
                    Kind::Toggle => "Quick control",
                    _ => "Windows setting",
                };
                c.text_center(kind, x + 12., 212., w - 24., 12., 0, DIM)
            } else {
                c.text_center(&short(&state, 34), x + 12., 214., w - 24., 13., 1, LIGHT)
            }
            let about = control(e).map(|i| {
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
            });
            let row = usize::from(about.is_some());
            if let Some(about) = about {
                c.text_center(about, x + 12., 268., w - 24., 13., 0, LIGHT)
            }
            self.preview_row(c, row, "Where", &short(&description(e), chars), false);
            let name = if e.kind == Kind::Command {
                "Command"
            } else {
                "Address"
            };
            self.preview_row(c, row + 1, name, &short(&e.target, chars), false);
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
            let [red, green, blue] = if c.is_pale() {
                [0xb3243f, 0x16704a, 0x2a55b8]
            } else {
                [0xff768b, 0x63d8a4, 0x82aeff]
            };
            for (i, (name, val, tint)) in [
                ("R", n >> 16, red),
                ("G", n >> 8 & 255, green),
                ("B", n & 255, blue),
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
    }
    /// The answer again in the pane, larger and with what can be copied.
    fn answer_pane(&self, c: &Canvas, a: &Answer) {
        let left = self.control_origin();
        if let Some(n) = a.rgb {
            self.preview_light(c, left + 195., 163., 112., n);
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
            self.preview_light(c, left + 195., 226., 90., WHITE);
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
            keycaps(c, left + 120., 383., "Enter");
            c.text("Copy", left + 127., 393., 40., 12., 1, LIGHT);
            keycaps(c, left + 266., 383., "Ctrl Enter");
            c.text("Paste", left + 273., 393., 44., 12., 1, LIGHT);
        }
    }
}
/// Live rows always refer to regular files, including extensionless ones.
fn file_type(e: &Entry) -> String {
    std::path::Path::new(e.target.as_ref())
        .extension()
        .and_then(|v| v.to_str())
        .filter(|v| !v.is_empty() && v.chars().count() <= 7)
        .map_or_else(|| "File".into(), str::to_uppercase)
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
pub fn description(e: &Entry) -> String {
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
fn symbol(e: &Entry) -> Glyph {
    use Glyph::*;
    match control(e) {
        Some(i) => [
            Wifi, Bluetooth, Moon, Sun, Night, BellOff, Airplane, Volume, Mic, Volume, Volume,
        ][i],
        None if e.kind == Kind::File => File,
        None if e.kind == Kind::Command => Identifier,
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
        .map_or(
            if e.kind == Kind::App { Window } else { Sliders },
            |(_, g)| g,
        ),
    }
}
/// The name over a group of one kind.
fn kind_heading(kind: Kind, pinning: bool) -> &'static str {
    match kind {
        Kind::App => "APPLICATIONS",
        // The only files offered to the Dock are folders.
        Kind::File if pinning => "FOLDERS",
        Kind::File => "FILES",
        Kind::Settings => "WINDOWS SETTINGS",
        Kind::Command => "SUITE",
        Kind::Toggle => "QUICK CONTROLS",
        Kind::Capture => "CAPTURES",
        Kind::Transcript => "TRANSCRIPTS",
        Kind::Note => "NOTES",
    }
}
fn section_title(label: &str) -> &str {
    match label {
        "SUGGESTED" => "Suggested",
        "RECENTLY OPENED" => "Recently opened",
        "RUNNING" => "Running",
        "APPLICATIONS" => "Applications",
        "FOLDERS" => "Folders",
        "FILES" => "Files",
        "WINDOWS SETTINGS" => "Windows settings",
        "SUITE" => "Suite",
        "SUITE & WEB" => "Suite & web",
        "QUICK CONTROLS" => "Quick controls",
        "CAPTURES" => "Captures",
        "TRANSCRIPTS" => "Transcripts",
        "NOTES" => "Notes",
        other => other,
    }
}
/// The middle for text of `size` that shares a baseline with a name of
/// `beside` set on `mid`.
fn level(mid: f32, beside: f32, size: f32) -> f32 {
    mid + (beside - size) * 0.18
}
/// The width kept for a shortcut in the Classic footer.
fn key_room(keys: &str) -> f32 {
    match keys {
        "Enter" => 22.,
        "Tab" => 32.,
        _ => 52.,
    }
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
    fn preview_tracks_the_divider_and_keeps_click_targets_aligned() {
        let mut bar = populated();
        for width in [360, 390, 490] {
            bar.resizing = Some(width);
            let left = bar.left();
            assert_eq!(left, 960. - width as f32);
            assert_eq!(bar.hit(left, 240.), Some(Hit::Divider));
            let origin = (960. + left - 390.) / 2.;
            for (action, x, w) in BUTTONS {
                assert!(origin + x > left && origin + x + w < 960.);
                assert_eq!(
                    bar.hit(origin + x + w / 2., 385.),
                    Some(Hit::Button(action))
                );
            }
            bar.prefs.preview_paths = false;
            assert_eq!(bar.hit(left + 52., 260.), None);
            bar.prefs.preview_paths = true;
            assert_eq!(bar.hit(left + 52., 260.), Some(Hit::Button(Action::Path)));
        }
        bar.apply_preview();
        assert_eq!(bar.left(), 570.);
        bar.set("ask history");
        assert_eq!(bar.selected().unwrap().target.as_ref(), "answers");
    }

    #[test]
    fn hit_targets() {
        let mut b = populated();
        b.prefs.search_layout = SearchLayout::Classic;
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
        assert_eq!(b.hit(572., 348.), Some(Hit::Divider));
        assert_eq!(b.hit(576., 348.), None);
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
        let top = b.plate.y.x;
        // Hovering a row washes it and leaves the selection where it was.
        b.hover.target = Some(Hit::Row(3));
        assert!(b.update(0.06, false));
        let wash = b.hover.amount(Hit::Row(3));
        assert!(wash > 0. && wash < 1.);
        assert_eq!((b.search.index(), b.plate.y.x), (0, top));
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
            peak = peak.max(b.plate.y.x);
            frames += 1;
            assert!(frames < 400)
        }
        assert_eq!(b.plate.y.x, goal);
        // From the tall best match to a row it takes the row's height too.
        assert_eq!(b.plate.h.x, b.row_height());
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
    fn paste_replaces_a_selection_without_splitting_unicode() {
        let mut b = populated();
        b.select_all = true;
        b.paste("a😀z");
        b.move_cursor(2);
        b.extend(1);
        assert_eq!(b.selected_text(), "😀");
        b.paste("文\r\n本");
        assert_eq!((b.query.as_str(), b.cursor), ("a文 本z", 4));
        b.paste(&"😀".repeat(512));
        assert_eq!(b.query, format!("a文 本{}z", "😀".repeat(512)));
        b.select_all = true;
        b.paste("");
        assert!(b.select_all);
        b.edit(None, false);
        assert!(b.query.is_empty());
    }
    #[test]
    fn category_uses_the_full_catalog_and_preserves_the_query() {
        let mut b = populated();
        b.extend(3);
        let selected = b.selected_text().to_owned();
        b.filter_key(1);
        assert_eq!(b.category, SearchCategory::Apps);
        assert_eq!(b.selected_text(), selected);
        assert!(
            !b.web_row
                && b.search
                    .hits
                    .iter()
                    .all(|h| b.search.entry(h.id).unwrap().kind == Kind::App)
        );
        b.set("");
        assert_eq!(b.search.hits.len(), 14);
        b.select(13);
        assert!(b.selected().is_some());
        b.search
            .set_artifacts([(Kind::Transcript, "Studio", 22), (Kind::Note, "Apple", 21)]);
        b.filter_key(5);
        assert_eq!(b.selected().unwrap().title.as_ref(), "Studio");
        b.set("studio");
        assert_eq!(b.search.hits.len(), 1);
        assert_eq!(b.selected().unwrap().kind, Kind::Transcript);
        b.filter_key(2);
        let generation = b.search.generation;
        b.search
            .add_file(generation, "Studio.txt", "c:/Studio.txt", "Work");
        assert_eq!(b.selected().unwrap().kind, Kind::File);
        b.filter_key(4);
        for g in [generation, b.search.generation] {
            b.search.add_file(g, "Studio.txt", "c:/Studio.txt", "Work");
        }
        assert!(b
            .search
            .hits
            .iter()
            .all(|h| b.search.entry(h.id).unwrap().kind == Kind::Settings));
        b.set("3+2");
        assert!(b.answer.is_none());
        b.filter_key(0);
        assert!(b.answer.is_some() && b.search.scope.is_none());
        b.set("studio");
        b.filter_key(3);
        b.filter_key(3);
        assert_eq!(b.query, "studio");
        assert!(b.web_row);
    }
    #[test]
    fn streamlined_hits_follow_the_answer_and_filter_regions() {
        let mut b = Launcher::new(false);
        b.preview = false;
        b.set("18% of 249");
        b.update(0.045, false);
        assert!(b.result_in.x > 0. && b.result_in.x < 1.);
        b.update(0., true);
        assert_eq!(b.result_in.x, 1.);
        assert_eq!(b.hit(620., 32.), Some(Hit::Categories));
        assert_eq!(b.hit(200., 140.), Some(Hit::Answer));
        assert_eq!(b.hit(200., 290.), Some(Hit::Button(Action::Paste)));
        assert_eq!(b.hit(200., 407.), Some(Hit::Button(Action::Equation)));
        assert_eq!(b.hit(200., 408.), None);
        assert_eq!(b.hit(65., 459.), Some(Hit::Preview));
        // Enter is on the card, so the foot offers the menu alone.
        assert_eq!(b.hit(640., 230.), Some(Hit::Answer));
        assert_eq!(b.hit(495., 459.), None);
        assert_eq!(b.hit(593., 459.), Some(Hit::Actions));
        b.show_filters();
        assert!(b.menu.is_some());
        assert_eq!(b.hit(200., 140.), None);
        b.dismiss_menu();
        b.choose_category(SearchCategory::Apps);
        assert!(b.answer.is_none());
        assert_eq!(b.hit(495., 459.), None);
    }
    #[test]
    fn type_menu_limits_recognized_words_to_the_chosen_shelf_items() {
        use search::ShelfType;
        let mut b = Launcher::new(false);
        b.search.index_shelf([
            (
                Kind::Capture,
                "Poster",
                9,
                Some(ShelfType::Image),
                "After the last light",
            ),
            (
                Kind::Note,
                "Summary",
                6,
                Some(ShelfType::Note),
                "After the last light",
            ),
        ]);
        b.set("after the last light");
        assert!(!b
            .search
            .hits
            .iter()
            .any(|h| b.search.entry(h.id).unwrap().kind == Kind::Capture));
        b.choose_filter(SearchCategory::Shelf, Some(ShelfType::Image));
        assert_eq!(b.search.hits.len(), 1);
        assert_eq!(b.selected().unwrap().title.as_ref(), "Poster");
        b.show_filters();
        let menu = b.menu.as_ref().unwrap();
        assert!(menu.y >= 52. && menu.y + menu.height() <= 440.);
        b.dismiss_menu();
        b.filter_key(0);
        assert_eq!(b.search.shelf_type, None);
        b.choose_filter(SearchCategory::Shelf, Some(ShelfType::Note));
        assert_eq!(b.selected().unwrap().title.as_ref(), "Summary");
        b.clear_session();
        assert_eq!(b.search.shelf_type, None);
        assert_eq!(b.category, SearchCategory::All);
    }
    #[test]
    fn filter_hits_respect_hidden_buttons_arguments_and_pinning() {
        let mut b = populated();
        b.prefs.search_layout = SearchLayout::Classic;
        for preview in [false, true] {
            b.preview = preview;
            for (i, &(group, ..)) in FILTERS.iter().enumerate() {
                let x = b.filters_left() + (i as f32 + 0.5) * FILTER_STEP;
                assert_eq!(b.hit(x, 32.), Some(Hit::Filter(group)));
            }
            assert_eq!(b.hit(b.filters_left() - 18., 32.), Some(Hit::ClearQuery));
        }
        b.prefs.search_filters = false;
        assert!(!b.has_filters());
        b.filter_key(2);
        assert!(b.has_filters());
        b.argument = Some("test".into());
        b.filter_key(1);
        assert!(!b.has_filters() && b.category == SearchCategory::Files);
        b.enter_pin_mode(0);
        b.filter_key(5);
        assert_eq!(b.search.scope, Some(search::PINNABLE));
        assert!(!b.has_filters());
        b.leave_pin_mode();
        b.clear_session();
        assert!(b.search.scope.is_none() && b.category == SearchCategory::All);
    }
    #[test]
    fn direct_target_precedes_web_search() {
        let mut b = populated();
        b.set(r#"  "C:\Work\Notes for 東京.html"  "#);
        assert_eq!(
            b.selected().unwrap().target.as_ref(),
            r"C:\Work\Notes for 東京.html"
        );
        let long = format!("C:/{}notes.html", "illustrations/".repeat(18));
        b.select_all = true;
        b.paste(&long);
        assert_eq!(b.query, long);
        b.edit(Some('日'), false);
        assert!(b.selected().unwrap().target.ends_with("notes.html日"));
        b.paste(&"x".repeat(QUERY_LIMIT));
        assert_eq!(b.query, format!("{long}日"));
        assert!(!b.status.is_empty());
        b.set("https://example.org/notes");
        assert_eq!(b.selected().unwrap().target.as_ref(), b.query);
        assert!(b.web_row);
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
        // A typed query gets the web row under the results, with only Ask
        // below it, and the best match stays selected.
        assert!(b.web_row);
        assert_eq!(web(&b), Some(b.search.hits.len() - 2));
        assert_eq!(b.search.index(), 0);
        let row = b.search.entry(b.search.hits[web(&b).unwrap()].id).unwrap();
        assert_eq!(b.title(row), "Search the web for “studio”");
        // Files that arrive later land above it.
        let g = b.search.generation;
        b.search
            .add_file(g, "Studio notes.txt", "C:/Work/Studio notes.txt", "Work");
        b.place_web_row();
        assert_eq!(web(&b), Some(b.search.hits.len() - 2));
        assert_eq!(b.search.index(), 0);
        // Asked for by name, the command ranks on its own and keeps its title.
        b.set("web");
        assert!(!b.web_row && web(&b).is_some());
        // The home list and answers get no added web row.
        b.set("");
        assert!(!b.web_row);
        b.set("2+2");
        assert!(b.answer.is_some() && !b.web_row);
        // Nothing matches: the web row comes first, ready for Enter.
        b.set("zzqxjv kkpw");
        assert!(b.web_row);
        assert_eq!((b.search.hits.len(), b.found()), (2, 0));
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
    fn a_request_goes_to_ask_first_and_a_name_does_not() {
        let mut b = populated();
        let ask = |b: &Launcher| {
            let mut hits = b.search.hits.iter();
            hits.position(|h| b.search.entry(h.id).unwrap().target.as_ref() == ASK)
        };
        let chosen = |b: &Launcher| b.selected().map(|e| b.title(e));
        // Under the results of a name, and never what Enter takes there.
        assert!(b.ask_row);
        assert_eq!(ask(&b), Some(b.search.hits.len() - 1));
        assert_eq!((b.search.index(), b.found()), (0, b.search.hits.len() - 2));
        // A request that names an app of this PC, or none.
        for words in [
            "open studio 3",
            "Quit Studio 4",
            "set a timer for 5 minutes",
        ] {
            b.set(words);
            assert_eq!((ask(&b), b.search.index()), (Some(0), 0), "{words}");
            assert_eq!(chosen(&b), Some(format!("Ask Sable: {words}")));
            assert_eq!(b.verb(), "Ask");
        }
        // Files that come in later push it nowhere, and whoever has chosen
        // one of them keeps it.
        b.set("open studio 3");
        for (n, name) in ["open studio 3.txt", "open studio 33.txt"]
            .iter()
            .enumerate()
        {
            let batch = b.search.generation;
            b.search.add_file(batch, name, name, "");
            b.place_web_row();
            assert_eq!(ask(&b), Some(0));
            if n == 0 {
                assert_eq!(b.search.index(), 0);
                b.select(1)
            }
        }
        assert_eq!(b.search.index(), 1);
        // The same shape without such an app is a title or a question.
        for words in ["kill bill", "open house", "find peace in chaos"] {
            b.set(words);
            assert_ne!(ask(&b), Some(0), "{words}");
        }
        // A question goes before the web, and after what was found.
        b.set("why is the sky blue");
        assert_eq!(chosen(&b), Some("Ask Sable: why is the sky blue".into()));
        assert_eq!(b.search.hits.len(), 2);
        // A name that begins as a request does stays a name.
        b.inventory.apps[0].name = "Open Studio".into();
        let mut data = std::mem::take(&mut b.inventory);
        data.apps.truncate(3);
        b.install(data);
        b.set("open studio");
        assert_eq!(chosen(&b).as_deref(), Some("Open Studio"));
        // Not for who has switched acts off, nor beside a sum, nor at home.
        b.prefs.ask_acts = false;
        b.set("open studio 2");
        assert!(b.ask_row && ask(&b) != Some(0));
        b.set("2+2");
        assert!(!b.ask_row && ask(&b).is_none());
        b.set("");
        assert!(!b.ask_row);
        // Found by its own name it is a command that asks for the words.
        b.set("ask sable");
        assert!(!b.ask_row);
        assert_eq!(chosen(&b).as_deref(), Some("Ask Sable…"));
        assert_eq!(b.verb(), "Run");
    }
    #[test]
    fn density_keeps_hits_scroll_and_actions_in_sync() {
        use SearchLayout::*;
        for (layout, density, h) in [
            (Streamlined, LauncherDensity::Compact, 32.),
            (Streamlined, LauncherDensity::Comfortable, 40.),
            (Classic, LauncherDensity::Comfortable, 44.),
            (Classic, LauncherDensity::Compact, 34.),
        ] {
            let mut b = populated();
            b.prefs.search_layout = layout;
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
    /// A compact Search is its field alone until there is something to
    /// answer. Its outline, its hits and its height move as one.
    #[test]
    fn compact_opens_with_a_query_and_closes_without_one() {
        let mut b = populated();
        b.prefs.search_compact = true;
        b.preview = false;
        b.set("");
        b.apply_preview();
        b.preview = false;
        let tall = |b: &Launcher| match b.outline() {
            Outline::Round { h, .. } => h,
            _ => unreachable!(),
        };
        assert!(b.collapsed());
        assert_eq!((b.height(), tall(&b)), (FIELD, FIELD));
        assert_eq!(b.hit(200., 30.), Some(Hit::Input));
        for y in [64., 115., 200., 460.] {
            assert_eq!(b.hit(100., y), None);
        }
        // Resting closed, it asks for no frames.
        assert!(!b.update(1. / 60., false));
        b.edit(Some('s'), false);
        assert!(!b.collapsed());
        assert!(b.update(1. / 60., false));
        assert!(b.height() > FIELD && b.height() < HEIGHT);
        assert_eq!(tall(&b), b.height());
        // A row still under the edge cannot be pressed yet.
        assert_eq!(b.hit(100., b.height() + 1.), None);
        let mut frames = 0;
        while b.update(1. / 60., false) {
            frames += 1;
            assert!(b.height() < HEIGHT + 6. && frames < 90)
        }
        assert_eq!(b.height(), HEIGHT);
        assert_eq!(b.hit(100., 110.), Some(Hit::Row(0)));
        b.edit(None, true);
        assert!(b.collapsed());
        b.update(1., true);
        assert_eq!(b.height(), FIELD);
        // The list can be asked for with nothing typed. Clearing closes it.
        b.expand();
        b.update(1., true);
        assert_eq!(b.height(), HEIGHT);
        b.set("studio");
        b.set("");
        assert!(b.collapsed());
        // Off, it is never anything but the whole panel.
        b.prefs.search_compact = false;
        b.apply_preview();
        assert_eq!(b.height(), HEIGHT);
    }
    /// One step glides. A key held down keeps the plate on the chosen row.
    #[test]
    fn a_held_key_never_leaves_the_plate_behind() {
        let mut b = populated();
        b.select(1);
        assert!(b.plate.y.x < b.selected_top());
        b.update(1. / 60., false);
        for i in 2..9 {
            b.select(i);
            assert_eq!(b.plate.y.x, b.selected_top());
            assert_eq!(b.scroll.x, b.scroll_to);
            b.update(1. / 60., false);
        }
    }
    #[test]
    fn scroll_and_slide() {
        let mut b = populated();
        b.select(1);
        assert!(b.update(1. / 165., false));
        // On its way from the best match to the row under it.
        assert!(b.plate.y.x > 72. && b.plate.y.x < b.selected_top());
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
fn file_progress_and_actions_follow_the_query_and_divider() {
    let mut b = Launcher::new(true);
    b.files = Some(crate::live::FileWorker::new(Preferences {
        search_scope: platform_win::preferences::SearchScopePreset::Deep,
        search_roots: vec![],
        ..Default::default()
    }));
    b.choose_category(SearchCategory::Files);
    b.set("read");
    b.preview = true;
    assert!(b.searching_files());
    b.search.add_file_with_info(
        b.search.generation,
        "README",
        "C:/README",
        "C:",
        Some(search::FileInfo {
            bytes: 0,
            modified_ms: None,
        }),
    );
    assert_eq!(file_type(b.selected().unwrap()), "File");
    assert!(b.update(0.1, false));
    assert!(b.file_elapsed >= 0.08);
    b.prefs.signal_mode = SignalMode::Still;
    b.update(0.1, false);
    assert_eq!(b.file_elapsed, -1.);
    b.prefs.signal_mode = SignalMode::Classic;
    b.prefs.icon_micro_animations = false;
    b.update(0.1, false);
    assert_eq!(b.file_elapsed, -1.);
    b.prefs.icon_micro_animations = true;
    b.prefs.signal_mode = SignalMode::Matrix;
    b.update(1., true);
    assert_eq!(b.file_elapsed, -1.);
    for width in [360, 390, 490] {
        b.prefs.preview_width = width;
        let center = (b.left() + b.width()) / 2.;
        assert_eq!(
            b.hit(center - 90., 380.),
            Some(Hit::Button(Action::Primary))
        );
        assert_eq!(
            b.hit(center + 75., 380.),
            Some(Hit::Button(Action::Location))
        );
        assert_eq!(b.hit(center, 260.), Some(Hit::Button(Action::Path)));
        b.prefs.preview_paths = false;
        assert_eq!(b.hit(center, 260.), None);
        b.prefs.preview_paths = true;
    }
    b.choose_category(SearchCategory::Apps);
    b.update(1., true);
    assert!(!b.searching_files());
    assert_eq!(b.file_elapsed, 0.);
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
        b.click_input(&r, 60. + r.caret_x(&b.query, 4), false);
        assert_eq!(b.cursor, 4);
        b.move_cursor(b.cursor + 1);
        assert_eq!(b.cursor, 5);
    }
    unsafe { windows::Win32::System::Ole::OleUninitialize() }
}
