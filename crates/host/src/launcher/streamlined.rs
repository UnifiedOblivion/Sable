use super::*;
use search::ShelfType;

const TYPES: [(ShelfType, &str, Glyph); 5] = [
    (ShelfType::Image, "Screenshots", Glyph::Image),
    (ShelfType::Recording, "Recordings", Glyph::Video),
    (ShelfType::Text, "Recognized text", Glyph::TextScan),
    (ShelfType::Transcript, "Transcripts", Glyph::Wave),
    (ShelfType::Note, "Assistant notes", Glyph::Reply),
];

fn category_name(group: SearchCategory) -> &'static str {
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
        let keyline = if p.contrast { 0.45 } else { 0.105 };
        for (hit, x, w) in LEFT {
            let preview = hit == Hit::Preview;
            c.fill(
                x,
                445.,
                w,
                33.,
                10.,
                WHITE,
                if preview && self.preview { 0.135 } else { 0.06 },
            );
            c.ring(x, 445., w, 33., 10., WHITE, keyline, c.px);
            c.wash(x, 445., w, 33., 10., self.hover.amount(hit));
            if preview {
                c.ring(x + 9., 455., 18., 13., 2.6, WHITE, 0.9, 1.4);
                c.line(x + 19., 455., x + 19., 468., 1.3, WHITE, 0.9);
                if self.preview {
                    c.fill(x + 21., 457., 4., 9., 1., WHITE, 0.6)
                }
            } else {
                c.glyph(Glyph::Gear, x + 9., 452.5, 18., WHITE)
            }
        }
        let hint = match self.hover.target {
            Some(Hit::Button(Action::Preferences)) => "Settings   Ctrl ,",
            Some(Hit::Preview) if self.preview => "Hide preview   Ctrl P",
            Some(Hit::Preview) => "Show preview   Ctrl P",
            Some(Hit::Categories) => "Filter results   Ctrl /",
            _ if self.argument.is_some() => "Tab to return to Search",
            _ if self.category == SearchCategory::Shelf => "Shelf   ·   Esc to go back",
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
        if !self.status.is_empty() || !self.search_progress(c, p, 100., start - 111.) {
            c.text(
                if self.status.is_empty() {
                    hint
                } else {
                    &self.status
                },
                100.,
                461.,
                start - 111.,
                12.,
                0,
                muted,
            );
        }
        if !self.actionable() {
            return;
        }
        c.fill(start, 445., 278., 33., 10., WHITE, 0.094);
        c.ring(start, 445., 278., 33., 10., WHITE, keyline, c.px);
        for (hit, dx, w) in RIGHT {
            c.wash(start + dx, 445., w, 33., 10., self.hover.amount(hit));
        }
        let action = match self.primary() {
            "Open" if self.selected().is_some_and(|e| e.kind == Kind::Command) => "Run command",
            "Copy" => "Copy answer",
            other => other,
        };
        c.text_center(action, start + 6., 461., 108., 13., 1, WHITE);
        c.ring(start + 116., 451., 26., 21., 6., WHITE, keyline + 0.1, 1.);
        c.glyph(Glyph::Return, start + 121., 453., 16., WHITE);
        c.fill(start + 154., 452., c.px, 19., 0., WHITE, 0.16);
        c.text("Actions", start + 165., 461., 54., 12.5, 1, muted);
        key(c, start + 221., 451., 47., "Ctrl K")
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
        let half = w / 2.;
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
        c.fill(15., 99., w - 30., 134., 13., WHITE, 0.095);
        c.ring(
            15.,
            99.,
            w - 30.,
            134.,
            13.,
            WHITE,
            if p.contrast { 0.4 } else { 0.06 },
            c.px,
        );
        c.wash(15., 99., w - 30., 134., 13., self.hover.amount(Hit::Answer));
        for y in [100., 187.] {
            c.fill(half, y, c.px, 45., 0., WHITE, 0.13);
        }
        c.line(half - 8., 166., half + 8., 166., 2., WHITE, 0.94);
        for y in [160., 172.] {
            c.line(half + 2., y, half + 8., 166., 2., WHITE, 0.94);
        }
        for side in 0..2 {
            let x = if side == 0 { 31. } else { half + 24. };
            let room = half - 55.;
            let (value, caption, zone) = if let Some(t) = &self.time {
                let reading = if side == 0 { &t.0 } else { &t.1 };
                (&*reading.clock, reading.city, reading.date.as_str())
            } else if side == 0 {
                (self.query.trim(), "Expression", "")
            } else {
                (a.text.as_str(), "Answer", "")
            };
            let size = [29., 24., 19., 15.]
                .into_iter()
                .find(|&s| c.measure(value, s, 1) < room)
                .unwrap_or(13.);
            c.text_center(caption, x, 128., room, 13., 1, muted);
            c.text_center(
                value,
                x,
                if zone.is_empty() { 175. } else { 164. },
                room,
                size,
                1,
                WHITE,
            );
            c.text_center(zone, x, 205., room, 12.5, 0, muted);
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
            c.text_right(shortcut, w - 177., mid, 147., 12., 1, muted);
        }
    }
}
