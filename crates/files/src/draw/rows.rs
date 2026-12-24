//! The sheet with the files on it. Every row in sight is drawn anew in every
//! picture, so nothing can be left behind from the one before.
use super::{line, marks, Skin};
use crate::{
    layout::{state_y, BAR_ROOM, HEAD, INSET, TEXT},
    Files, Folder, PaneLayout, Part, Rect, Spot,
};
use platform_win::listing::{By, Place, ALWAYS, AWAY, FOLDER, HERE, HIDDEN};
use render::{mix, Canvas, Cut, Glyph, InterfaceStyle, Line, TABULAR, WHITE};

/// The marks that turn text round or hide in it. A name is shown without
/// them, so its letters stand in the order they are in.
fn turns(c: char) -> bool {
    matches!(c, '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'
        | '\u{2066}'..='\u{2069}' | '\u{feff}' | '\u{61c}')
}
/// What a pane's files are read on. `marked` is the one of two that the
/// keyboard is in.
pub(super) fn draw_paper(c: &Canvas, s: &Skin, at: Rect, marked: bool) {
    match s.body.style {
        InterfaceStyle::Sable => {
            marks::paper(c, s.sheet, at, 3.);
            if marked {
                let hue = c.theme().map_or(s.hue, |t| t.highlight);
                c.ring(at.x, at.y, at.w, at.h, 10., hue, 0.7, c.px.max(1.))
            }
        }
        _ if marked => {
            // The line over the pane the keyboard is in.
            let hue = if s.is(InterfaceStyle::Focus) {
                s.quiet()
            } else {
                s.hue
            };
            let (x, w) = (at.x + INSET, at.w - 2. * INSET);
            c.fill(x, at.y, w, 2. * c.px, 0., hue, 0.9)
        }
        _ => {}
    }
}
impl Files {
    pub(super) fn draw_sheet(&self, c: &Canvas, s: &Skin, i: usize) {
        let l = &self.layout.panes[i];
        let mine = i == self.at_pane();
        let s = &s.there();
        let _ink = c.pale_scope(s.sheet.light);
        let page = self.panes()[i].page.is_some();
        if !page {
            self.draw_header(c, s, i, l)
        }
        if let Some(state) = self.state(i) {
            return self.draw_state(c, s, i, &state);
        }
        if page {
            return self.draw_page(c, s, i, l);
        }
        let Some(f) = &self.panes()[i].folder else {
            return;
        };
        let list = l.list;
        let _clip = c.clip_scope(list.x, list.y, list.w, list.h);
        self.draw_chosen(c, s, i, f, l);
        // Two panes: the one without the keyboard steps back.
        let dim = if mine || self.panes().len() < 2 {
            1.
        } else {
            0.72
        };
        for row in l.rows.clone() {
            self.draw_row(c, s, (i, row), f, l, dim)
        }
        self.draw_thumb(c, i, l);
        if let Some((pane, band)) = self.band() {
            if pane == i {
                let r = if s.is(InterfaceStyle::Dither) { 0. } else { 3. };
                let hue = if s.is(InterfaceStyle::Focus) || c.theme().is_some() {
                    WHITE
                } else {
                    s.hue
                };
                c.fill(band.x, band.y, band.w, band.h, r, hue, 0.13);
                c.ring(band.x, band.y, band.w, band.h, r, hue, 0.75, c.px)
            }
        }
    }
    fn draw_header(&self, c: &Canvas, s: &Skin, i: usize, l: &PaneLayout) {
        let pane = &self.panes()[i];
        let sort = pane.sort();
        let bin = Place::of(pane.shown_path(self.now)) == Some(Place::Bin);
        let moving = self.moving_column().filter(|m| m.0 == i);
        for (by, x, w) in l.columns.iter().copied() {
            let spot = Spot::Column(i, by);
            let on = sort.by == by;
            // While the line beside it is pulled, it is only in the way.
            let hot = self.over == Some(spot) && self.edge().is_none();
            let ink = if on || hot { WHITE } else { s.quiet() };
            let ink = if moving.is_some_and(|m| m.1 == by) {
                mix(ink, 0, 0.5)
            } else {
                ink
            };
            if hot && moving.is_none() {
                marks::face(c, s, Rect::new(x, l.header.y + 3., w - 2., HEAD - 6.), 0.06)
            }
            let right = by == By::Size;
            let from = x + if by == By::Name { INSET - 8. } else { 8. };
            let room = w - (from - x) - 8.;
            let name = crate::words::column(by, bin);
            let y = l.header.mid();
            let wide = c.renderer().line_width(name, 12., 0);
            let label = Line {
                right,
                ..line(name, from, y, room, 12., ink)
            };
            c.line_of(label);
            if on {
                let g = if sort.down { Glyph::Down } else { Glyph::Up };
                let at = if right {
                    from + room - wide - 16.
                } else {
                    from + wide + 5.
                };
                c.glyph_stamp(g, at, y - 5., 10., s.quiet())
            }
            if self.edge() == Some((i, by)) {
                let left = l.columns.iter().position(|c| c.0 == by)
                    > l.columns.iter().position(|c| c.0 == By::Name);
                let edge = if left { x } else { x + w };
                c.fill(
                    c.snap(edge),
                    l.header.y + 6.,
                    c.px,
                    HEAD - 12.,
                    0.,
                    WHITE,
                    0.4,
                )
            }
        }
        if let Some((_, by, to)) = moving {
            let place = |by| l.columns.iter().position(|c| c.0 == by).unwrap_or(0);
            let (_, x, w) = l.columns[place(to)];
            let x = if place(to) > place(by) { x + w } else { x };
            c.fill(
                c.snap(x) - c.px,
                l.header.y + 4.,
                2.,
                HEAD - 8.,
                0.,
                s.hue,
                1.,
            )
        }
        // Files under the header have gone up behind it.
        let scrolled = pane.folder.as_ref().is_some_and(|f| f.top > 0.);
        let line = match (s.body.style, s.body.contrast) {
            (_, true) => 0.4,
            (InterfaceStyle::Focus, _) if !scrolled => 0.,
            (InterfaceStyle::Dither, _) if !scrolled => 0.,
            _ if scrolled => 0.14,
            _ => 0.06,
        };
        if line > 0. {
            let y = c.snap(l.header.foot()) - c.px;
            c.fill(l.sheet.x, y, l.sheet.w, c.px, 0., WHITE, line)
        }
    }
    /// Where a row is drawn, inside the sheet's edge.
    fn row_rect(&self, i: usize, row: usize, l: &PaneLayout) -> Rect {
        let w = l.list.w - 8. - if l.thumb.is_some() { BAR_ROOM - 6. } else { 0. };
        Rect::new(l.list.x + 4., self.row_y(i, row), w, self.row.height())
    }
    /// What lies under the rows: the one the pointer is on, and those that
    /// are chosen. Chosen neighbours lie on one plate.
    fn draw_chosen(&self, c: &Canvas, s: &Skin, i: usize, f: &Folder, l: &PaneLayout) {
        let active = self.active && i == self.at_pane();
        let high = self.row.height();
        if let Some(Spot::Row(p, row) | Spot::Beside(p, row)) = self.over {
            let chosen = f.entry(row).is_some_and(|e| f.chosen.has(e));
            if p == i && !chosen && self.band().is_none() {
                let at = self.row_rect(i, row, l);
                self.draw_hover(c, s, at)
            }
        }
        let pane = &self.panes()[i];
        let has = |row: usize| f.entry(row).is_some_and(|e| f.chosen.has(e));
        let light = self.pointer.filter(|_| i == self.at_pane());
        let mut row = l.rows.start;
        while row < l.rows.end {
            if !has(row) {
                row += 1;
                continue;
            }
            let from = row;
            while row < l.rows.end && has(row) {
                row += 1
            }
            let mut at = self.row_rect(i, from, l);
            at.h = (row - from) as f32 * high;
            // A run that goes on past the edge shows no corner there.
            if from == l.rows.start && from > 0 && has(from - 1) {
                at.y -= high;
                at.h += high
            }
            if row == l.rows.end && has(row) {
                at.h += high
            }
            if f.chosen.count() == 1 {
                let y = from as f64 * high as f64;
                at.y += (pane.slid(y, self.now) - y) as f32
            }
            let lit = light.filter(|p| at.grown(40.).has(*p) && !self.by_keys);
            marks::chosen(c, s, at, (high, 32.), lit, active)
        }
        let row = f.cursor_row().filter(|r| l.rows.contains(r));
        if let Some(row) = row.filter(|_| self.by_keys && self.part == Part::List && active) {
            let entry = f.entry(row).unwrap_or(0);
            if f.chosen.count() != 1 || !f.chosen.has(entry) {
                marks::cursor(c, s, self.row_rect(i, row, l), active)
            }
        }
    }
    pub(super) fn draw_hover(&self, c: &Canvas, s: &Skin, at: Rect) {
        if let Some(t) = c.theme() {
            return c.inked(false, || {
                c.ring(
                    at.x + 0.5,
                    at.y + 0.5,
                    at.w - 1.,
                    at.h - 1.,
                    0.,
                    t.text,
                    1.,
                    1.,
                )
            });
        }
        let a = if s.is(InterfaceStyle::Sable) {
            0.05
        } else {
            0.04
        };
        c.fill(at.x, at.y, at.w, at.h, marks::corner(c, s, at.h), WHITE, a)
    }
    fn draw_row(
        &self,
        c: &Canvas,
        s: &Skin,
        (i, row): (usize, usize),
        f: &Folder,
        l: &PaneLayout,
        dim: f32,
    ) {
        let Some(entry) = f.entry(row) else { return };
        let e = entry as usize;
        let at = self.row_rect(i, row, l);
        let chosen = f.chosen.has(entry);
        let faded = f.list.is(e, HIDDEN) || f.cut.has(entry);
        let theme = c.theme().filter(|_| chosen);
        // On a theme's highlight there is one colour for words.
        let _own = theme.map(|_| c.pale_scope(false));
        let (loud, quiet) = match theme {
            Some(t) => (t.chosen, t.chosen),
            None if faded => (mix(s.quiet(), 0, 0.2), mix(s.quiet(), 0, 0.28)),
            None if chosen => (WHITE, mix(s.quiet(), WHITE, 0.4)),
            None if dim < 1. => (s.quiet(), mix(s.quiet(), 0, 0.2)),
            None => (WHITE, s.quiet()),
        };
        let y = at.mid();
        for (by, x, w) in l.columns.iter().copied() {
            if by == By::Name {
                self.draw_name(
                    c,
                    s,
                    (f, entry),
                    (x, y, w),
                    loud,
                    if faded { 0.5 } else { dim },
                );
                continue;
            }
            CELL.with_borrow_mut(|text| {
                self.cell(f, entry, by, text);
                c.line_of(Line {
                    weight: TABULAR,
                    right: by == By::Size,
                    // The end of a path says more than its middle.
                    cut: if by == By::From {
                        Cut::Middle
                    } else {
                        Cut::End
                    },
                    ..line(text, x + 8., y, w - 16., 12., quiet)
                });
            })
        }
    }
    fn draw_name(
        &self,
        c: &Canvas,
        s: &Skin,
        (f, entry): (&Folder, u32),
        (x, y, w): (f32, f32, f32),
        ink: u32,
        alpha: f32,
    ) {
        let (e, size) = (entry as usize, self.row.icon());
        let from = x + INSET - 8.;
        let top = y - size / 2.;
        if f.list.is(e, FOLDER) && c.theme().is_some() {
            // In the colour of its name, on the highlight too.
            c.glyph_stamp(Glyph::Folder, from, top, size, ink)
        } else if f.list.is(e, FOLDER) {
            marks::folder(c, s, from, top, size, alpha)
        } else {
            let shared = self.shared.borrow();
            let ending = f.list.extension(f.list.kind(e));
            let own = f.icons.get(&entry).and_then(Option::as_ref);
            let kind = || shared.kinds.of(ending, self.icon_px())?.icon.as_ref();
            if let Some(icon) = own.or_else(kind) {
                marks::icon(c, icon, (from, top), size, alpha)
            }
        }
        let name = f.list.shown(e);
        let from = from + size + 8.;
        let mut room = x + w - 8. - from;
        if f.list.is(e, AWAY | HERE | ALWAYS) {
            // The marks stand under one another at the end of the column.
            room -= 22.;
            let at = x + w - 24.;
            let ink = if c.theme().is_some() {
                ink
            } else {
                mix(s.quiet(), WHITE, 0.15)
            };
            marks::cloud(c, s, &f.list, e, (at, y - 7.), ink)
        }
        let mut text = &*name;
        let plain: String;
        if name.contains(turns) {
            plain = name.chars().filter(|c| !turns(*c)).collect();
            text = &plain;
            // What the file is, apart from what its name makes of it.
            let ending = f.list.extension(f.list.kind(e));
            if !ending.is_empty() && !f.list.is(e, FOLDER) {
                let tag = format!(".{ending}");
                let wide = c.renderer().line_width(&tag, 11., 1) + 12.;
                room -= wide + 8.;
                let end = from + c.renderer().line_width(text, TEXT, 0).min(room) + 8.;
                c.ring(end, y - 8., wide, 16., 4., 0xf0a020, 0.8, 1.);
                let mut l = line(&tag, end + 6., y, wide, 11., 0xf0a020);
                l.weight = 1;
                c.line_of(l);
            }
        }
        let whole = Line {
            cut: Cut::Middle,
            ..line(text, from, y, room, TEXT, ink)
        };
        if f.filter.trim().is_empty() || !self.draw_match(c, s, &f.filter, whole) {
            c.line_of(whole);
        }
    }
    /// A name with what the filter found in it in colour. False where that is
    /// not one plain piece of it.
    fn draw_match(&self, c: &Canvas, s: &Skin, filter: &str, l: Line) -> bool {
        let wanted = filter.trim();
        let one = !wanted.contains([' ', '*', '?']);
        if !one || !l.text.is_ascii() || c.theme().is_some() {
            return false;
        }
        let width = |t: &str| c.renderer().line_width(t, l.size, l.weight);
        let at = l
            .text
            .as_bytes()
            .windows(wanted.len())
            .position(|w| w.eq_ignore_ascii_case(wanted.as_bytes()));
        let Some(at) = at.filter(|_| width(l.text) <= l.w) else {
            return false;
        };
        let to = at + wanted.len();
        let hue = if s.is(InterfaceStyle::Focus) && !s.body.light {
            WHITE
        } else {
            mix(s.hue, WHITE, if s.sheet.light { 0. } else { 0.25 })
        };
        let rest = mix(l.ink, s.quiet(), 0.7);
        for (from, to, ink) in [(0, at, rest), (at, to, hue), (to, l.text.len(), rest)] {
            c.line_of(Line {
                text: &l.text[from..to],
                x: l.x + width(&l.text[..from]),
                w: l.w,
                ink,
                ..l
            });
        }
        true
    }
    pub(super) fn draw_thumb(&self, c: &Canvas, i: usize, l: &PaneLayout) {
        let Some(t) = l.thumb else { return };
        let near = matches!(self.over, Some(Spot::Thumb(p) | Spot::Track(p, _)) if p == i);
        let (w, a) = if near { (6., 0.5) } else { (3., 0.2) };
        c.fill(t.right() - w, t.y, w, t.h, w / 2., WHITE, a)
    }
    fn draw_state(&self, c: &Canvas, s: &Skin, i: usize, state: &crate::words::State) {
        let list = self.layout.panes[i].list;
        let y = list.y + state_y(list);
        let (x, w) = (list.x + 16., list.w - 32.);
        let mark = 40.;
        if y - list.y > 72. {
            marks::folder(c, s, list.x + (list.w - mark) / 2., y - 66., mark, 0.7)
        }
        let centre = |text: &str, y: f32, size: f32, weight: u8, ink: u32| {
            let wide = c.renderer().line_width(text, size, weight).min(w);
            c.line_of(Line {
                weight,
                cut: Cut::Middle,
                ..line(text, x + (w - wide) / 2., y, wide + 1., size, ink)
            });
        };
        centre(&state.title, y, 15., 1, WHITE);
        if !state.more.is_empty() {
            centre(&state.more, y + 24., 12.5, 0, s.quiet())
        }
        let Some(step) = self.control(Spot::Step(i)).map(|c| c.at) else {
            return;
        };
        let spot = Some(Spot::Step(i));
        let a = match (self.pressed() == spot, self.over == spot) {
            (true, _) => 0.18,
            (_, true) => 0.13,
            _ => 0.085,
        };
        marks::face(c, s, step, a);
        c.line_of(Line {
            weight: 1,
            ..line(state.step, step.x + 14., step.mid(), step.w, TEXT, WHITE)
        });
        if self.by_keys && self.part == Part::List && i == self.at_pane() {
            marks::ring(c, s, step)
        }
    }
}
thread_local! {
    static CELL: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}
