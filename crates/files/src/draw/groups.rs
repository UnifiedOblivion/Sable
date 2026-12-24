//! The headings over the groups of a folder.
use super::{line, marks, Skin};
use crate::{
    groups::{HEADING, MARK},
    layout::TEXT,
    words, Files, Folder, PaneLayout, Part, Rect, Spot,
};
use render::{Canvas, Glyph, InterfaceStyle, Line, TABULAR, WHITE};

impl Files {
    pub(super) fn draw_groups(&self, c: &Canvas, s: &Skin, i: usize, f: &Folder, l: &PaneLayout) {
        let keys = self.by_keys && self.part == Part::List && self.active && i == self.at_pane();
        for h in &l.headings {
            // The words stand nearer to their own files than to those above.
            let y = h.at.y + HEADING / 2. + 3.;
            let mark = self.over == Some(Spot::FoldGroup(i, h.of));
            let hot = mark || self.over == Some(Spot::Group(i, h.of));
            if mark {
                let at = Rect::new(h.at.x + 4., y - 11., 22., 22.);
                marks::face(c, s, at, 0.08)
            }
            let glyph = if h.folded { Glyph::Right } else { Glyph::Down };
            let ink = if hot { WHITE } else { s.quiet() };
            c.glyph_stamp(glyph, h.at.x + 9., y - 6., 12., ink);
            let x = h.at.x + MARK + 2.;
            let count = words::counted(h.count);
            let r = c.renderer();
            let last = r.line_width(&count, 12., TABULAR);
            let room = h.at.right() - x - last - 12.;
            let name = Line {
                weight: 1,
                ..line(&h.name, x, y, room, TEXT, WHITE)
            };
            let wide = r.width_of(&name).min(room);
            c.line_of(name);
            let x = x + wide + 8.;
            c.line_of(Line {
                weight: TABULAR,
                // A line is not set in less room than its own height.
                ..line(&count, x, y, last.max(12.) + 1., 12., s.quiet())
            });
            let x = c.snap(x + last + 12.);
            // Focus has nothing but its words.
            let a = match (s.body.style, s.body.contrast || c.theme().is_some()) {
                (_, true) => 0.4,
                (InterfaceStyle::Focus, _) => 0.,
                _ => 0.08,
            };
            if a > 0. && x < h.at.right() {
                c.fill(x, c.snap(y), h.at.right() - x, c.px, 0., WHITE, a)
            }
            if keys && f.on_head == Some(h.of) {
                let at = Rect::new(h.at.x, y - 13., h.at.w, 26.);
                marks::cursor(c, s, at, self.active)
            }
        }
    }
}
