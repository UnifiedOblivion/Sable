use super::*;
use search::ShelfType;

const TYPES: [(ShelfType, &str, Glyph); 5] = [
    (ShelfType::Image, "Screenshots", Glyph::Image),
    (ShelfType::Recording, "Recordings", Glyph::Video),
    (ShelfType::Text, "Recognized text", Glyph::TextScan),
    (ShelfType::Transcript, "Transcripts", Glyph::Wave),
    (ShelfType::Note, "Assistant notes", Glyph::Reply),
];

pub(super) fn category_name(group: SearchCategory) -> &'static str {
    use SearchCategory::*;
    match group {
        All => "All types",
        Apps => "Apps",
        Files => "Files",
        Actions => "Actions",
        Settings => "Settings",
        Shelf => "Shelf",
    }
}

const LEFT: [(Hit, f32, f32); 2] = [
    (Hit::Button(Action::Preferences), 14., 36.),
    (Hit::Preview, 52., 36.),
];
/// The keys at the right of the foot, the last one first, and their widths.
const RIGHT: [(Hit, f32); 3] = [(Hit::Actions, 126.), (Hit::Tab, 118.), (Hit::Enter, 104.)];
/// Where a line of words in the foot is set.
const FOOT_LINE: f32 = 461.;
pub(super) const ACTIONS: [(Action, Glyph, &str, &str); 3] = [
    (
        Action::Paste,
        Glyph::Return,
        "Paste into previous app",
        "Ctrl Enter",
    ),
    (
        Action::Expression,
        Glyph::Copy,
        "Copy original query",
        "Ctrl C",
    ),
    (
        Action::Equation,
        Glyph::Command,
        "Copy query and answer",
        "Ctrl Shift C",
    ),
];
/// The name of an answer's action and its keys.
pub(super) fn action_words(action: Action) -> (&'static str, &'static str) {
    ACTIONS
        .iter()
        .find(|a| a.0 == action)
        .map_or(("", ""), |a| (a.2, a.3))
}
impl Launcher {
    pub(super) fn streamlined(&self) -> bool {
        self.pinning.is_none() && self.prefs.search_layout == SearchLayout::Streamlined
    }
    pub fn show_filters(&mut self) {
        if self.argument.is_some() || self.pinning.is_some() {
            return;
        }
        let mut rows = vec![menu::Item::new(
            Action::Category(SearchCategory::All, None),
            "All types",
            Glyph::Sliders,
            "Ctrl 0",
        )
        .one_of(self.category == SearchCategory::All)];
        for (i, &(group, glyph, _)) in FILTERS.iter().enumerate() {
            rows.push(
                menu::Item::new(
                    Action::Category(group, None),
                    category_name(group),
                    glyph,
                    ["Ctrl 1", "Ctrl 2", "Ctrl 3", "Ctrl 4", "Ctrl 5"][i],
                )
                .one_of(self.category == group && self.search.shelf_type.is_none()),
            );
        }
        if self.category == SearchCategory::Shelf {
            for (i, (kind, label, glyph)) in TYPES.into_iter().enumerate() {
                let item = menu::Item::new(
                    Action::Category(SearchCategory::Shelf, Some(kind)),
                    label,
                    glyph,
                    "",
                )
                .one_of(self.search.shelf_type == Some(kind));
                rows.push(if i == 0 { item.group() } else { item });
            }
        }
        let start = rows.iter().position(menu::Item::checked).unwrap_or(0);
        let mut m = Menu::new(rows, Some(menu::CHROME), 0);
        m.x = self.width() - menu::WIDTH - 15.;
        m.y = 54_f32.min(440. - m.height());
        m.from = Some((self.width() - 90., 32.));
        m.over = true;
        m.start(start);
        self.exiting = None;
        self.menu = Some(m);
    }
    pub(super) fn picker(&self, c: &Canvas, p: Palette) {
        let (label, glyph) = TYPES
            .iter()
            .find(|(t, ..)| Some(*t) == self.search.shelf_type)
            .map(|&(_, label, g)| (label, g))
            .unwrap_or_else(|| {
                (
                    category_name(self.category),
                    FILTERS
                        .iter()
                        .find(|(g, ..)| *g == self.category)
                        .map_or(Glyph::Sliders, |t| t.1),
                )
            });
        let x = self.filters_left();
        let w = self.width() - x - 16.;
        let open = self
            .menu
            .as_ref()
            .is_some_and(|m| matches!(m.rows[0].action, Action::Category(..)));
        // It is quiet until it narrows the search or is under the pointer.
        let on = open || self.category != SearchCategory::All;
        let r = c.pill(34.).min(12.);
        if on || p.contrast {
            c.fill(x, 15., w, 34., r, WHITE, if open { 0.13 } else { 0.08 });
            let line = if p.contrast { 0.45 } else { 0.08 };
            c.ring(x, 15., w, 34., r, WHITE, line, c.px)
        }
        c.wash(x, 15., w, 34., r, self.hover.amount(Hit::Categories));
        let ink = if on { WHITE } else { p.secondary_ink() };
        c.glyph(glyph, x + 10., 23.5, 17., p.secondary_ink());
        c.text(label, x + 35., 32., w - 61., 13., 1, ink);
        let mid = x + w - 16.;
        let dir = if open { -1. } else { 1. };
        for side in [-1., 1.] {
            c.line(
                mid + side * 4.,
                32. - dir * 2.,
                mid,
                32. + dir * 2.,
                1.5,
                p.secondary_ink(),
                1.,
            )
        }
    }
    fn actionable(&self) -> bool {
        self.answer.is_some() || self.selected().is_some()
    }
    /// What Tab does with what is chosen.
    pub(super) fn tab_word(&self) -> &'static str {
        let setting = |e: &Entry| matches!(e.kind, Kind::Settings | Kind::Toggle);
        if self.aliasing || (self.streamlined() && self.argument.is_some()) {
            "Back"
        } else if self.answer.is_none() && self.selected().is_some_and(setting) {
            "Open page"
        } else {
            "Arguments"
        }
    }
    /// Whether the foot offers a key. Enter is there for a tile or a control
    /// on the stage: a result in the list says itself what Enter does.
    fn offers(&self, hit: Hit) -> bool {
        match hit {
            Hit::Enter => {
                self.stage()
                    && self
                        .place(self.search.index())
                        .is_some_and(|p| matches!(p.form, Form::Tile | Form::Control))
            }
            Hit::Tab => {
                self.answer.is_none()
                    && (self.argument.is_some()
                        || self.selected().is_some_and(|e| {
                            matches!(e.kind, Kind::App | Kind::Settings | Kind::Toggle)
                        }))
            }
            _ => self.actionable(),
        }
    }
    /// The keys the foot offers now, from the right, each with its place.
    fn foot_keys(&self) -> impl Iterator<Item = (Hit, f32, f32)> + '_ {
        let mut end = self.width() - 14.;
        RIGHT
            .into_iter()
            .filter(|(hit, _)| self.offers(*hit))
            .map(move |(hit, w)| {
                end -= w;
                (hit, end, w)
            })
    }
    pub(super) fn foot_hit(&self, x: f32) -> Option<Hit> {
        LEFT.into_iter()
            .chain(self.foot_keys())
            .find(|(_, l, w)| (*l..*l + *w).contains(&x))
            .map(|(hit, ..)| hit)
    }
    /// The foot is quiet: two tools, what was found, and the keys that are of
    /// use here.
    pub(super) fn foot(&self, c: &Canvas, p: Palette) {
        let muted = p.secondary_ink();
        let r = c.pill(32.).min(10.);
        for (hit, x, w) in LEFT {
            let preview = hit == Hit::Preview;
            // Only the tool that is on keeps a plate.
            if preview && self.preview {
                c.fill(x, 445., w, 32., r, WHITE, 0.09)
            }
            if p.contrast {
                c.ring(x, 445., w, 32., r, WHITE, 0.45, c.px)
            }
            let hot = self.hover.amount(hit);
            c.wash(x, 445., w, 32., r, hot);
            let ink = if hot > 0.5 || (preview && self.preview) {
                WHITE
            } else {
                muted
            };
            if preview {
                c.ring(x + 9., 454.5, 18., 13., 3., ink, 0.95, 1.5);
                c.line(x + 20., 455.2, x + 20., 466.8, 1.4, ink, 0.95);
                let share = self.pane_share();
                if share > 0. {
                    c.fill(x + 21.5, 457., 3.5, 8., 1., ink, 0.85 * share)
                }
            } else {
                self.gesturing(c, Moving::Gear, (x + 9., 452.), 18., ink, p)
            }
        }
        let mut start = self.width() - 14.;
        for (hit, x, w) in self.foot_keys() {
            start = x;
            let hot = self.hover.amount(hit);
            c.wash(x, 445., w, 32., r, hot);
            if p.contrast {
                c.ring(x, 445., w, 32., r, WHITE, 0.45, c.px)
            }
            let (word, keys) = match hit {
                Hit::Enter => (self.verb(), "Enter"),
                Hit::Tab => (self.tab_word(), "Tab"),
                _ => ("Actions", "Ctrl K"),
            };
            let ink = if hit == Hit::Enter { WHITE } else { muted };
            let from = keycaps(c, x + w - 8., 451., keys);
            c.text_right(word, x, FOOT_LINE, from - x - 8., 12.5, 1, ink)
        }
        let room = start - 100. - 12.;
        if !self.status.is_empty() {
            c.text(&self.status, 100., FOOT_LINE, room, 12.5, 1, WHITE)
        } else if !self.search_progress(c, p, 100., room) {
            self.foot_status(c, room, muted)
        }
    }
    /// What Search holds, or what the tool under the pointer is.
    fn foot_status(&self, c: &Canvas, room: f32, muted: u32) {
        let found = self.search.hits.len() - usize::from(self.web_row);
        let text = match self.hover.target {
            Some(Hit::Button(Action::Preferences)) => "Settings   Ctrl ,".into(),
            Some(Hit::Preview) if self.preview => "Hide preview   Ctrl P".into(),
            Some(Hit::Preview) => "Show preview   Ctrl P".into(),
            Some(Hit::Categories) => "Filter results   Ctrl /".into(),
            _ if self.answer.is_some() || self.query.is_empty() && !self.cards() => String::new(),
            _ if found == 1 => "1 result".into(),
            _ if found == 0 => "No results".into(),
            _ => format!("{found} results"),
        };
        let back = match self.category {
            SearchCategory::All => "",
            SearchCategory::Shelf => "Esc to go back",
            _ => "Esc to search all types",
        };
        c.text(&text, 100., FOOT_LINE, room, 12.5, 0, muted);
        let x = 100. + c.measure(&text, 12.5, 0) + if text.is_empty() { 0. } else { 14. };
        // A hint that would be cut says less than none.
        if c.measure(back, 12.5, 0) <= 100. + room - x {
            c.text(back, x, FOOT_LINE, 100. + room - x, 12.5, 0, muted)
        }
    }
}
