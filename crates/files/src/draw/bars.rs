//! The title bar with its tabs, the row with the path, and the list that
//! opens below the path.
use super::{line, marks, Skin};
use crate::{
    layout::{CHOICE, INSET, PART, SMALL, TEXT},
    well::FILTER_TEXT,
    words, Choice, Deed, Field, Files, Part, Rect, Shape, Spot,
};
use platform_win::listing::Place;
use render::{mix, Canvas, Glyph, InterfaceStyle, Line, WHITE};

/// The red of a close button, as Windows has it.
const RED: u32 = 0xc42b1c;

impl Files {
    pub(super) fn draw_title(&self, c: &Canvas, s: &Skin) {
        for i in 0..self.tabs.len() {
            self.draw_tab(c, s, i)
        }
        self.draw_glyph(c, s, Spot::NewTab, Glyph::Plus, true);
        self.draw_captions(c, s)
    }
    fn draw_tab(&self, c: &Canvas, s: &Skin, i: usize) {
        let spot = Spot::Tab(i);
        let Some(tab) = self.control(spot) else {
            return;
        };
        let (at, on) = (tab.at, i == self.tab);
        let close = self.control(Spot::CloseTab(i)).map(|c| c.at);
        let hot = [Some(spot), Some(Spot::CloseTab(i))].contains(&self.over);
        // One tab needs no plate to tell it from the others.
        if on && self.tabs.len() > 1 {
            self.draw_open_tab(c, s, at)
        } else if hot && self.tabs.len() > 1 {
            marks::face(c, s, at, 0.05)
        }
        let ink = match (on, self.active) {
            (true, true) => WHITE,
            (true, false) => mix(WHITE, s.quiet(), 0.6),
            _ if hot => mix(s.quiet(), WHITE, 0.5),
            _ => s.quiet(),
        };
        let t = &self.tabs[i];
        let (x, y) = (at.x + 8., at.mid() - 8.);
        let (path, seen) = (
            t.panes[t.pane].shown_path(self.now),
            if on { 1. } else { 0.7 },
        );
        match Place::of(path) {
            Some(_) if self.draw_own(c, path, (x, y), 16., seen) => {}
            Some(place) => c.glyph_stamp(marks::of_place(place), x, y, 16., ink),
            None if self.draw_any_folder(c, (x, y), 16., seen) => {}
            None => marks::folder(c, s, x, y, 16., seen),
        }
        let shows_close = close.filter(|_| on || hot);
        let right = shows_close.map_or(at.right() - 8., |c| c.x - 4.);
        let from = at.x + 32.;
        let weight = u8::from(on && self.tabs.len() > 1 && s.is(InterfaceStyle::Focus));
        c.line_of(Line {
            weight,
            ..line(&tab.name, from, at.mid(), right - from, 12.5, ink)
        });
        if shows_close.is_some() && (self.tabs.len() > 1 || hot) {
            self.draw_small(c, s, Spot::CloseTab(i), Glyph::Close)
        }
    }
    fn draw_open_tab(&self, c: &Canvas, s: &Skin, at: Rect) {
        let r = c.pill(at.h);
        if let Some(t) = c.theme() {
            return c.inked(false, || {
                c.ring(
                    at.x + 1.,
                    at.y + 1.,
                    at.w - 2.,
                    at.h - 2.,
                    0.,
                    t.highlight,
                    1.,
                    2.,
                )
            });
        }
        match s.body.style {
            InterfaceStyle::Sable => c.selection(at.x, at.y, at.w, at.h, r, s.hue, s.body),
            InterfaceStyle::Dither => {
                c.fill(at.x, at.y, at.w, at.h, r, WHITE, 0.08);
                c.dither_fade(at.x + 6., at.y, at.w - 12., at.h, s.hue, 0.38)
            }
            InterfaceStyle::Focus => c.fill(at.x, at.y, at.w, at.h, r, WHITE, 0.07),
        }
    }
    /// A small round button inside another control.
    fn draw_small(&self, c: &Canvas, s: &Skin, spot: Spot, g: Glyph) {
        let Some(at) = self.control(spot).map(|c| c.at) else {
            return;
        };
        let hot = self.over == Some(spot);
        if hot {
            marks::face(c, s, at, 0.13)
        }
        let ink = if hot { WHITE } else { s.quiet() };
        c.glyph_stamp(g, at.x + (at.w - 12.) / 2., at.mid() - 6., 12., ink)
    }
    /// The window's own buttons, as thin as Windows draws them.
    fn draw_captions(&self, c: &Canvas, s: &Skin) {
        for spot in [Spot::Least, Spot::Most, Spot::Close] {
            let Some(at) = self.control(spot).map(|c| c.at) else {
                continue;
            };
            let hot = self.over == Some(spot);
            let down = self.pressed() == Some(spot);
            let red = spot == Spot::Close && hot;
            if red && c.theme().is_none() {
                c.inked(false, || {
                    c.fill(at.x, at.y, at.w, at.h, 0., RED, if down { 0.8 } else { 1. })
                })
            } else if hot {
                c.fill(
                    at.x,
                    at.y,
                    at.w,
                    at.h,
                    0.,
                    WHITE,
                    if down { 0.13 } else { 0.08 },
                )
            }
            let ink = match (red || hot, self.active) {
                (true, _) => WHITE,
                (_, true) => mix(s.quiet(), WHITE, 0.6),
                _ => mix(s.quiet(), 0x808088, 0.6),
            };
            let _ink = c.pale_scope(c.is_pale() && !red);
            let (x, y) = (c.snap(at.x + at.w / 2.), c.snap(at.mid()));
            marks::caption(c, spot, self.maximized, (x, y), ink)
        }
    }
    pub(super) fn draw_bar(&self, c: &Canvas, s: &Skin) {
        self.draw_glyph(c, s, Spot::Back, Glyph::Left, self.can(Deed::Back));
        self.draw_glyph(c, s, Spot::Forward, Glyph::Right, self.can(Deed::Forward));
        self.draw_glyph(c, s, Spot::Up, Glyph::Up, self.can(Deed::Up));
        for i in 0..self.layout.panes.len() {
            self.draw_path(c, s, i);
            self.draw_filter(c, s, i)
        }
        self.draw_look(c, s);
        let split = self.panes().len() > 1;
        self.draw_window(c, s, Spot::Split, 0.5, split);
        self.draw_window(c, s, Spot::Preview, -0.62, self.beside.on)
    }
    /// The button with the ways to show a folder. It has the present one on
    /// it, and rests on a page, which has only one.
    fn draw_look(&self, c: &Canvas, s: &Skin) {
        let Some(at) = self.control(Spot::View).map(|c| c.at) else {
            return;
        };
        let there = self.pane().page.is_none();
        let ink = match (there, self.over == Some(Spot::View)) {
            (true, true) => WHITE,
            _ => s.quiet(),
        };
        if there {
            self.draw_face(c, s, Spot::View)
        }
        let rows = self.pane().shape == Shape::Details;
        c.fade(if there { 1. } else { 0.4 }, || {
            marks::look(c, at.x + 7., at.mid() - 8., rows, ink)
        })
    }
    fn draw_path(&self, c: &Canvas, s: &Skin, i: usize) {
        let l = &self.layout.panes[i];
        let written = self
            .address
            .as_ref()
            .filter(|a| a.pane == i && a.under.is_none());
        if let Some(a) = written {
            draw_box(c, s, l.path, true);
            let hint = if a.field.text.is_empty() {
                words::PATH_HINT
            } else {
                ""
            };
            let from = l.path.x + INSET;
            return draw_field(c, s, &a.field, hint, from, l.path, self.active);
        }
        if self.over == Some(Spot::Path(i)) {
            draw_box(c, s, l.path, false)
        }
        if l.cut {
            let ink = s.quiet();
            c.line_of(line(
                "…",
                l.path.x + INSET,
                l.path.mid() - 1.,
                14.,
                TEXT,
                ink,
            ));
        }
        let dim = self.panes().len() > 1 && i != self.at_pane();
        for (k, crumb) in l.crumbs.iter().enumerate() {
            let last = k + 1 == l.crumbs.len();
            let hot = self.over == Some(Spot::Crumb(i, k));
            let ink = if last && !dim || hot {
                WHITE
            } else {
                s.quiet()
            };
            self.draw_face(c, s, Spot::Crumb(i, k));
            let at = crumb.at;
            c.line_of(line(
                &crumb.name,
                at.x + 6.,
                at.mid(),
                at.w - 11.,
                TEXT,
                ink,
            ));
            let inside = Spot::Inside(i, k);
            let Some(arrow) = self.control(inside).map(|c| c.at) else {
                continue;
            };
            // Behind the last part it is there to be found, not to be seen.
            let near = self.over == Some(inside);
            if near || !last {
                self.draw_face(c, s, inside);
                let ink = if near { WHITE } else { s.faint() };
                c.glyph_stamp(Glyph::Right, arrow.x + 2., arrow.mid() - 5., 10., ink)
            }
        }
    }
    fn draw_filter(&self, c: &Canvas, s: &Skin, i: usize) {
        let at = self.layout.panes[i].filter;
        let pane = &self.panes()[i];
        let on = self.part == Part::Filter && i == self.at_pane() && self.address.is_none();
        let used = !pane.filter.text.is_empty();
        let hot = self.over == Some(Spot::Filter(i));
        if on || used || hot {
            draw_box(c, s, at, on)
        }
        let ink = if on || used || hot { WHITE } else { s.quiet() };
        c.glyph_stamp(Glyph::Search, at.x + 8., at.mid() - 7., 14., ink);
        if at.w < 60. {
            return;
        }
        let from = at.x + FILTER_TEXT;
        let below = self.control(Spot::Below(i)).map(|c| c.at);
        let aside = if used { 26. } else { 4. } + below.map_or(0., |b| b.w + 2.);
        let area = Rect::new(at.x, at.y, at.w - aside, at.h);
        let hint = if used { "" } else { words::FILTER };
        draw_field(c, s, &pane.filter, hint, from, area, on && self.active);
        if used {
            self.draw_small(c, s, Spot::ClearFilter(i), Glyph::Close)
        }
        if let Some(at) = below {
            self.draw_reach(c, s, Spot::Below(i), at, pane.is_below())
        }
    }
    /// How far the filter reaches, at its end: a word, or a sign where there
    /// is no room for one.
    fn draw_reach(&self, c: &Canvas, s: &Skin, spot: Spot, at: Rect, on: bool) {
        let hot = self.over == Some(spot);
        let theme = c.theme().filter(|_| on);
        if let Some(t) = theme {
            c.inked(false, || {
                c.fill(at.x, at.y, at.w, at.h, 0., t.highlight, 1.)
            })
        } else {
            if on && !s.is(InterfaceStyle::Focus) {
                c.fill(at.x, at.y, at.w, at.h, c.pill(at.h), s.hue, 0.22)
            }
            let a = match (on, hot) {
                (_, true) => 0.13,
                (true, _) => 0.09,
                _ => 0.04,
            };
            marks::face(c, s, at, a)
        }
        let _own = theme.map(|_| c.pale_scope(false));
        let ink = match theme {
            Some(t) => t.chosen,
            None if on || hot => WHITE,
            None => s.quiet(),
        };
        if at.w < 40. {
            let glyph = if on { Glyph::FolderOpen } else { Glyph::Folder };
            return c.glyph_stamp(glyph, at.x + (at.w - 12.) / 2., at.mid() - 6., 12., ink);
        }
        let word = if on {
            words::AND_BELOW
        } else {
            words::THIS_FOLDER
        };
        let wide = c.renderer().line_width(word, SMALL, 0);
        let x = at.x + (at.w - wide) / 2.;
        c.line_of(line(word, x, at.mid(), wide + 1., SMALL, ink));
    }
    pub(super) fn draw_choices(&self, c: &Canvas, s: &Skin) {
        let (Some(at), Some(a)) = (self.layout.choices, &self.address) else {
            return;
        };
        let p = super::over_files(s);
        marks::paper(c, p, at, 12.);
        let s = &s.there();
        let _ink = c.pale_scope(p.light);
        if let Some(trouble) = &a.trouble {
            let y = at.y + 4. + CHOICE / 2.;
            c.line_of(line(&trouble.title, at.x + 14., y, at.w - 28., TEXT, WHITE));
        }
        for (i, choice) in a.choices.iter().enumerate() {
            let Some(row) = self.control(Spot::Choice(i)).map(|c| c.at) else {
                continue;
            };
            if a.begins_part(i) {
                let strong = s.body.contrast || c.theme().is_some();
                let y = c.snap(row.y - PART / 2.);
                let a = if strong { 0.4 } else { 0.08 };
                c.fill(row.x + 8., y, row.w - 16., c.px, 0., WHITE, a)
            }
            let chosen = a.at == Some(i);
            if chosen {
                let words = match choice {
                    Choice::Deed(_) if a.under.is_none() => 8.,
                    _ => 32.,
                };
                marks::chosen(c, s, row, (row.h, words), None, true)
            } else if self.over == Some(Spot::Choice(i)) {
                c.fill(
                    row.x,
                    row.y,
                    row.w,
                    row.h,
                    marks::corner(c, s, row.h),
                    WHITE,
                    0.05,
                )
            }
            let theme = c.theme().filter(|_| chosen);
            let _own = theme.map(|_| c.pale_scope(false));
            let ink = theme.map_or(WHITE, |t| t.chosen);
            let quiet = theme.map_or(s.quiet(), |t| t.chosen);
            let (x, y) = (row.x + 8., row.mid() - 8.);
            // A folder, and where it is if its name does not say it.
            let folder = |name: &str, place: Option<Place>, path: Option<&str>| {
                let own = match place {
                    Some(place) => self.draw_own(c, &place.path(), (x, y), 16., 1.),
                    None => self.draw_any_folder(c, (x, y), 16., 1.),
                };
                match (place, theme) {
                    _ if own => {}
                    (Some(place), _) => c.glyph_stamp(marks::of_place(place), x, y, 16., quiet),
                    (_, Some(_)) => c.glyph_stamp(Glyph::Folder, x, y, 16., ink),
                    _ => marks::folder(c, s, x, y, 16., 1.),
                }
                let w = c.renderer().line_width(name, TEXT, 0).min(row.w - 48.);
                c.line_of(line(name, row.x + 32., row.mid(), row.w - 40., TEXT, ink));
                if let Some(path) = path {
                    let x = row.x + 32. + w + 14.;
                    let mut l = line(path, x, row.mid(), row.right() - 10. - x, SMALL, quiet);
                    l.cut = render::Cut::Middle;
                    c.line_of(l);
                }
            };
            let aside = |text: &str| {
                c.line_of(Line {
                    right: true,
                    ..line(text, row.x + 10., row.mid(), row.w - 20., SMALL, quiet)
                });
            };
            match choice {
                Choice::Folder { name, text } => {
                    let path = (text != name && a.under.is_none()).then_some(text.as_str());
                    folder(name, self.shared.borrow().place_called(text), path)
                }
                Choice::Visit { name, path, .. } => {
                    let place = Place::of(path);
                    let text = path.to_string_lossy();
                    folder(name, place, place.is_none().then_some(&text))
                }
                Choice::Column(by) => {
                    let (on, fits) = self.column_state(*by);
                    if on {
                        c.glyph_stamp(Glyph::Check, x, y, 16., if fits { ink } else { quiet })
                    }
                    let name = self.choice_name(choice);
                    let ink = if on { ink } else { quiet };
                    c.line_of(line(&name, row.x + 32., row.mid(), row.w - 40., TEXT, ink));
                    if on && !fits {
                        aside(words::NO_ROOM)
                    }
                }
                Choice::Deed(deed) => {
                    let (name, keys) = words::deed(*deed);
                    if self.is_on(choice) {
                        c.glyph_stamp(Glyph::Check, x, y, 16., ink)
                    }
                    // Under a control it leaves room for the mark.
                    let x = row.x + if a.under.is_some() { 32. } else { 10. };
                    c.line_of(line(name, x, row.mid(), row.right() - 10. - x, TEXT, ink));
                    aside(keys)
                }
            }
        }
    }
}
/// The well a text is written in.
pub(super) fn draw_box(c: &Canvas, s: &Skin, at: Rect, on: bool) {
    let r = c.pill(at.h);
    c.fill(
        at.x,
        at.y,
        at.w,
        at.h,
        r,
        WHITE,
        if on { 0.07 } else { 0.045 },
    );
    if on {
        let hue = c.theme().map_or(s.edge(0.2), |t| t.highlight);
        c.ring(at.x, at.y, at.w, at.h, r, hue, 1., 1.)
    }
}
/// A text that is written, with what is marked in it and its caret. The
/// caret stands still: nothing here wakes up only to blink.
pub(super) fn draw_field(
    c: &Canvas,
    s: &Skin,
    f: &Field,
    hint: &str,
    x: f32,
    area: Rect,
    caret: bool,
) {
    let y = area.mid();
    let r = c.renderer();
    let _clip = c.clip_scope(x - 1., area.y, area.right() - x - 4., area.h);
    let from = x - f.shift;
    if caret && !f.marked().is_empty() {
        for (at, wide) in r.spans(&f.text, f.marked(), TEXT, 0) {
            c.fill(from + at, y - 9., wide, 18., 2., s.hue, 0.45)
        }
    }
    let seen = f.seen();
    if seen.text.is_empty() {
        c.line_of(line(hint, x, y, area.w, TEXT, s.quiet()));
    } else {
        // Its end is pushed out of view, never cut.
        c.line_of(line(&seen.text, from, y, 8000., TEXT, WHITE));
    }
    if !seen.made.is_empty() {
        // What an input method has not written yet has a line under it.
        for (at, wide) in r.spans(&seen.text, seen.made, TEXT, 0) {
            c.fill(from + at, y + 8., wide, c.px, 0., WHITE, 0.8)
        }
    }
    if caret {
        let at = c.snap(from + r.edge(&seen.text, seen.caret, TEXT, 0));
        c.fill(at, y - 9., c.px.max(1.), 18., 0., WHITE, 0.95)
    }
}
