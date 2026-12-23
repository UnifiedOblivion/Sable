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
const RIGHT: [(Hit, f32, f32); 2] = [(Hit::Enter, 0., 154.), (Hit::Actions, 154., 124.)];
const ACTIONS: [(Action, Glyph, &str, &str); 3] = [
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
        .on(self.category == SearchCategory::All)];
        for (i, &(group, glyph, _)) in FILTERS.iter().enumerate() {
            rows.push(
                menu::Item::new(
                    Action::Category(group, None),
                    category_name(group),
                    glyph,
                    ["Ctrl 1", "Ctrl 2", "Ctrl 3", "Ctrl 4", "Ctrl 5"][i],
                )
                .on(self.category == group && self.search.shelf_type.is_none()),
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
                .on(self.search.shelf_type == Some(kind));
                rows.push(if i == 0 { item.group() } else { item });
            }
        }
        let start = rows.iter().position(menu::Item::checked).unwrap_or(0);
        let mut m = Menu::new(rows, Some(menu::CHROME), 0);
        m.x = self.width() - menu::WIDTH - 15.;
        m.y = 54_f32.min(440. - m.height());
        m.navigate(start as isize);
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
        c.fill(x, 15., w, 34., 10., WHITE, if open { 0.13 } else { 0.061 });
        c.ring(
            x,
            15.,
            w,
            34.,
            10.,
            WHITE,
            if p.contrast { 0.45 } else { 0.08 },
            c.px,
        );
        c.wash(x, 15., w, 34., 10., self.hover.amount(Hit::Categories));
        c.glyph(glyph, x + 10., 23.5, 17., p.secondary_ink());
        c.text(label, x + 35., 32., w - 61., 13., 1, WHITE);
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
    fn actions_left(&self) -> f32 {
        self.width() - 292.
    }
    fn actionable(&self) -> bool {
        self.answer.is_some() || self.selected().is_some()
    }
    pub(super) fn foot_hit(&self, x: f32) -> Option<Hit> {
        for (hit, l, w) in LEFT {
            if (l..l + w).contains(&x) {
                return Some(hit);
            }
        }
        if self.actionable() {
            for (hit, dx, w) in RIGHT {
                let l = self.actions_left() + dx;
                if (l..l + w).contains(&x) {
                    return Some(hit);
                }
            }
        }
        None
    }
    pub(super) fn foot(&self, c: &Canvas, p: Palette) {
        let muted = p.secondary_ink();
        let start = self.actions_left();
        for (hit, x, w) in LEFT {
            let preview = hit == Hit::Preview;
            // Two quiet tools. Only the one that is on keeps a plate.
            if preview && self.preview {
                c.fill(x, 445., w, 33., 10., WHITE, 0.1)
            }
            if p.contrast {
                c.ring(x, 445., w, 33., 10., WHITE, 0.45, c.px)
            }
            c.wash(x, 445., w, 33., 10., self.hover.amount(hit));
            if preview {
                c.ring(x + 9., 455., 18., 13., 3., WHITE, 0.9, 1.5);
                c.line(x + 20., 455.7, x + 20., 467.3, 1.4, WHITE, 0.9);
                if self.preview {
                    c.fill(x + 21.5, 457.5, 3.5, 8., 1., WHITE, 0.8)
                }
            } else {
                c.glyph(Glyph::Gear, x + 9., 452.5, 18., WHITE)
            }
        }
        if !self.status.is_empty() {
            c.text(&self.status, 100., 461., start - 111., 12., 1, WHITE)
        } else if !self.search_progress(c, p, 100., start - 111.) {
            self.foot_status(c, start - 111., muted)
        }
        if !self.actionable() {
            return;
        }
        let action = match self.primary() {
            "Open" if self.selected().is_some_and(|e| e.kind == Kind::Command) => "Run command",
            "Copy" => "Copy answer",
            other => other,
        };
        // The one thing Enter does wears the accent. Its name and its key
        // stand together at the plate's right end.
        let hot = self.hover.amount(Hit::Enter);
        let caps = start + 142.;
        let from = caps - 38. - c.measure(action, 13., 1);
        let (x, w) = (
            from.max(start + 2.) - 8.,
            caps + 6. - from.max(start + 2.) + 8.,
        );
        c.fill(x, 445., w, 33., 10., WHITE, 0.06 + 0.05 * hot);
        if p.contrast {
            c.ring(x, 445., w, 33., 10., WHITE, 0.6, c.px)
        } else {
            c.fill(x, 445., w, 33., 10., self.hue, 0.17 + 0.1 * hot);
            c.ring(x, 445., w, 33., 10., self.hue, 0.42, c.px)
        }
        c.text(action, x + 12., 461., w - 40., 13., 1, WHITE);
        keycaps(c, caps, 451.5, "Enter");
        c.wash(
            start + 154.,
            445.,
            124.,
            33.,
            10.,
            self.hover.amount(Hit::Actions),
        );
        let keys = keycaps(c, start + 270., 451.5, "Ctrl K");
        c.text_right("Actions", keys - 68., 461., 60., 12.5, 1, muted)
    }
    /// What Search holds and what a key would do next, when it is not busy.
    fn foot_status(&self, c: &Canvas, room: f32, muted: u32) {
        let hint = match self.hover.target {
            Some(Hit::Button(Action::Preferences)) => "Settings   Ctrl ,",
            Some(Hit::Preview) if self.preview => "Hide preview   Ctrl P",
            Some(Hit::Preview) => "Show preview   Ctrl P",
            Some(Hit::Categories) => "Filter results   Ctrl /",
            _ if self.argument.is_some() => "Tab to return to Search",
            _ if self.category == SearchCategory::Shelf => "Esc to go back",
            _ if self.category != SearchCategory::All => "Esc to search all types",
            _ if self.answer.is_some() => "Ctrl Enter to paste",
            _ if self
                .selected()
                .is_some_and(|e| matches!(e.kind, Kind::Settings | Kind::Toggle)) =>
            {
                "Tab to open settings"
            }
            _ if self.selected().is_some_and(|e| e.kind == Kind::App) => "Tab for arguments",
            _ => "",
        };
        let found = self.search.hits.len() - usize::from(self.web_row);
        let count = if self.answer.is_some() || (self.query.is_empty() && !self.cards()) {
            String::new()
        } else if found == 1 {
            "1 result".into()
        } else if found == 0 {
            "No results".into()
        } else {
            format!("{found} results")
        };
        let mut x = 100.;
        if !count.is_empty() {
            c.text(&count, x, 461., room, 12., 1, LIGHT);
            x += c.measure(&count, 12., 1) + 12.
        }
        // A hint that would be cut says less than none.
        if c.measure(hint, 12., 0) <= 100. + room - x {
            c.text(hint, x, 461., 100. + room - x, 12., 0, muted)
        }
    }
    pub(super) fn result_hit(&self, x: f32, y: f32) -> Option<Hit> {
        if !(15. ..self.width() - 15.).contains(&x) {
            return None;
        }
        if (99. ..233.).contains(&y) {
            return Some(Hit::Answer);
        }
        if (276. ..408.).contains(&y) {
            return Some(Hit::Button(ACTIONS[((y - 276.) / 44.) as usize].0));
        }
        None
    }
    pub(super) fn result(&self, c: &Canvas, a: &Answer, p: Palette) {
        let w = self.width();
        let muted = p.secondary_ink();
        c.text(
            if self.time.is_some() {
                "Time conversion"
            } else if self.query.trim().eq_ignore_ascii_case("uuid") {
                "Identifier"
            } else {
                "Calculator"
            },
            26.,
            82.,
            360.,
            12.5,
            1,
            muted,
        );
        c.fill(15., 99., w - 30., 134., 14., WHITE, 0.07);
        if !p.contrast {
            // The answer lights its own card from behind the result.
            let at = if self.time.is_some() {
                w * 0.62
            } else {
                w * 0.2
            };
            c.radial(
                15.,
                99.,
                w - 30.,
                134.,
                14.,
                (at, 252.),
                (w * 0.5, 120.),
                &[
                    (0., self.hue, 0.3),
                    (0.5, self.hue, 0.1),
                    (1., self.hue, 0.),
                ],
                if p.focus { 0.4 } else { 1. },
            );
            // In Dither that light breaks into points along the card's foot,
            // below the last line of text.
            c.dither_fade(27., 219., w - 54., 13., self.hue, p.dither * 0.75)
        }
        c.ring(
            15.,
            99.,
            w - 30.,
            134.,
            14.,
            WHITE,
            if p.contrast { 0.4 } else { 0.1 },
            c.px,
        );
        c.wash(15., 99., w - 30., 134., 14., self.hover.amount(Hit::Answer));
        if let Some(t) = &self.time {
            self.zones(c, t, muted)
        } else {
            // What was asked, small, and what it comes to, as large as fits.
            let (query, room) = (self.query.trim(), w - 72.);
            c.text(query, 36., 129., room, 14., 0, muted);
            let size = fitting(c, &a.text, room, &[46., 38., 30., 24., 19.]);
            c.text(&a.text, 36., 188. - size * 0.08, room, size, 1, WHITE);
        }
        c.text("Use this result", 26., 258., 360., 12.5, 1, muted);
        for (i, (act, icon, label, shortcut)) in ACTIONS.into_iter().enumerate() {
            let mid = 298. + 44. * i as f32;
            c.wash(
                15.,
                mid - 21.,
                w - 30.,
                42.,
                9.,
                self.hover.amount(Hit::Button(act)),
            );
            c.glyph(icon, 28., mid - 10., 20., muted);
            c.text(label, 62., mid, w - 240., 14., 1, WHITE);
            keycaps(c, w - 28., mid - 10., shortcut);
        }
    }
    /// The time that was given, then the time it is there, each with its
    /// city and its own date. The answer is the larger of the two.
    fn zones(&self, c: &Canvas, t: &crate::time_query::Conversion, muted: u32) {
        let w = self.width();
        let split = w * 0.4;
        for (reading, x, room, sizes, ink) in [
            (&t.0, 36., split - 66., [26., 22., 18.], LIGHT),
            (&t.1, split + 34., w - split - 68., [46., 38., 30.], WHITE),
        ] {
            c.text(reading.city, x, 129., room, 13.5, 1, ink);
            let size = fitting(c, &reading.clock, room, &sizes);
            c.text(&reading.clock, x, 173. - size * 0.04, room, size, 1, ink);
            c.text(&reading.date, x, 211., room, 12.5, 0, muted);
        }
        let mid = split + 2.;
        c.dot(mid, 171., 13., WHITE, 0.09);
        c.line(mid - 5., 171., mid + 5., 171., 1.6, WHITE, 1.);
        for y in [166.5, 175.5] {
            c.line(mid + 0.8, y, mid + 5., 171., 1.6, WHITE, 1.)
        }
    }
}
/// The largest of `sizes` that sets `text` within `room`, else the last.
fn fitting(c: &Canvas, text: &str, room: f32, sizes: &[f32]) -> f32 {
    sizes
        .iter()
        .copied()
        .find(|&s| c.measure(text, s, 1) <= room)
        .unwrap_or(sizes[sizes.len() - 1])
}
