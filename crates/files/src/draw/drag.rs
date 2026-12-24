//! Files on their way: what hangs from the pointer, the place they would go
//! to, and the words beside the pointer.
use super::{line, marks, over_files, rows::Inks, Skin};
use crate::{
    drag::{Not, LABEL},
    layout::TEXT,
    tile::told,
    words, Files, Rect, Spot,
};
use render::{mix, Canvas, Cut, Glyph, Image, InterfaceStyle, Line, WHITE};

/// The card in the hand: how high it is, how wide it gets, and the room
/// around it for its shadow.
const HIGH: f32 = 36.;
const WIDE: f32 = 236.;
const AROUND: f32 = 14.;
const ICON: f32 = 16.;
/// The pointer holds it from below, so that the words beside the pointer
/// have their place.
const UNDER: f32 = 6.;

impl Files {
    /// What of a window files would go to stands out, and what would become
    /// of them is said beside the pointer.
    pub(super) fn draw_drag(&self, c: &Canvas, s: &Skin) {
        let Some(drag) = &self.drag else { return };
        if drag.verb.is_ok() {
            if let Some((at, there)) = self.goal(drag.spot) {
                let _ink = there.then(|| c.pale_scope(s.sheet.light));
                if !matches!(drag.spot, Some(Spot::Blank(_))) && c.theme().is_none() {
                    marks::face(c, s, at, 0.1)
                }
                marks::ring(c, s, at)
            }
        }
        self.draw_label(c, s, matches!(drag.verb, Err(Not::Itself | Not::Allowed)))
    }
    /// The place a spot has, and whether it is on the sheet with the files.
    fn goal(&self, spot: Option<Spot>) -> Option<(Rect, bool)> {
        Some(match spot? {
            Spot::Blank(i) => (self.layout.panes.get(i)?.sheet.grown(-1.), true),
            Spot::Row(i, row) => {
                let l = self.layout.panes.get(i)?;
                if !l.rows.contains(&row) {
                    return None;
                }
                let at = match l.tiles.get(row - l.rows.start) {
                    Some(t) => t.at,
                    None => {
                        let at = self.place(i, row);
                        Rect::new(at.x + 4., at.y, l.list.w - 16., at.h)
                    }
                };
                // A row at the edge of the list is only partly to be seen.
                let (y, foot) = (at.y.max(l.list.y), at.foot().min(l.list.foot()));
                (Rect::new(at.x, y, at.w, (foot - y).max(1.)), true)
            }
            spot @ Spot::Cell(..) => (self.control(spot)?.at, true),
            spot => (self.control(spot)?.at, false),
        })
    }
    fn draw_label(&self, c: &Canvas, s: &Skin, no: bool) {
        let Some((said, name)) = self.drag_label() else {
            return;
        };
        let (before, after) = said.split_once("%1").unwrap_or((said, ""));
        let r = c.renderer();
        let first = r.line_width(before, TEXT, 0);
        let last = r.line_width(after, TEXT, 0);
        let room = (self.size.0 - 60. - first - last).clamp(40., 220.);
        let middle = r.line_width(&name, TEXT, 1).min(room);
        let mark = if no { 0. } else { 20. };
        let w = first + middle + last + mark + 20.;
        let Some((x, y)) = self.label_at(w) else {
            return;
        };
        let at = Rect::new(c.snap(x), c.snap(y), c.snap(w), LABEL);
        self.draw_slip(c, s, at);
        let _ink = c.pale_scope(s.sheet.light);
        let y = at.mid();
        let mut x = at.x + 10.;
        if !no {
            let glyph = match self.drag.as_ref().and_then(|d| d.verb.ok()) {
                Some(crate::Verb::Copy) => Glyph::Plus,
                Some(crate::Verb::Link) => Glyph::External,
                Some(crate::Verb::Bin) => Glyph::Trash,
                _ => Glyph::Right,
            };
            let ink = c.theme().map_or(mix(s.hue, WHITE, 0.25), |_| WHITE);
            c.glyph_stamp(glyph, x, y - 7., 14., ink);
            x += mark
        }
        // A little more room than it takes, or its end is cut.
        c.line_of(line(before, x, y, first + 1., TEXT, WHITE));
        x += first;
        c.line_of(Line {
            weight: 1,
            cut: Cut::Middle,
            ..line(&name, x, y, middle + 1., TEXT, WHITE)
        });
        c.line_of(line(after, x + middle, y, last + 1., TEXT, WHITE));
    }
    /// The paper of what hangs from the pointer.
    fn draw_slip(&self, c: &Canvas, s: &Skin, at: Rect) {
        let p = over_files(s);
        let r = match s.body.style {
            InterfaceStyle::Dither => 0.,
            InterfaceStyle::Focus => 4.,
            InterfaceStyle::Sable => 8.,
        };
        if c.theme().is_none() {
            c.shadow(at.x, at.y, at.w, at.h, r, 10.)
        }
        c.inked(false, || {
            let paper = [(0., p.raised, 1.), (1., p.base, 1.)];
            c.linear(at.x, at.y, at.w, at.h, r, false, &paper)
        });
        let _ink = c.pale_scope(s.sheet.light);
        let edge = if p.contrast || c.theme().is_some() {
            0.8
        } else {
            0.16
        };
        let inner = at.grown(-c.px / 2.);
        c.ring(inner.x, inner.y, inner.w, inner.h, r, WHITE, edge, c.px)
    }
    /// The picture of the chosen files that goes with the pointer, and where
    /// the pointer holds it, in pixels.
    pub fn in_hand(&self, s: &Skin) -> Option<(Image, (i32, i32))> {
        let i = self.at_pane();
        let f = self.pane().folder.as_ref()?;
        let n = f.chosen.count();
        let row = f.cursor_row().and_then(|r| f.entry(r));
        let entry = row
            .filter(|e| f.chosen.has(*e))
            .or_else(|| f.rows.iter().copied().find(|e| f.chosen.has(*e)))?;
        let name = match n {
            1 => told(f.shown(entry)).0.into_owned(),
            n => words::items(n),
        };
        let wide = self.renderer.line_width(&name, TEXT, 0) + 1.;
        let w = (wide + ICON + 30.).clamp(72., WIDE).ceil();
        let below = if n > 1 { 4. } else { 0. };
        let size = (w + 2. * AROUND + below, HIGH + 2. * AROUND + below);
        let image = self.renderer.snapshot(size.0, size.1, self.scale, |c| {
            let at = Rect::new(AROUND, AROUND, w, HIGH);
            if n > 1 {
                // More of them lie under it.
                self.draw_slip(c, s, Rect::new(at.x + below, at.y + below, w, HIGH))
            }
            self.draw_slip(c, s, at);
            let _ink = c.pale_scope(s.sheet.light);
            let (x, y) = (at.x + 10., at.mid() - ICON / 2.);
            let inks = Inks {
                loud: WHITE,
                quiet: s.quiet(),
                alpha: 1.,
                on_theme: false,
            };
            self.draw_icon(c, s, i, (f, entry), (x, y, ICON), inks);
            let from = x + ICON + 8.;
            c.line_of(Line {
                cut: Cut::Middle,
                weight: 1,
                ..line(&name, from, at.mid(), at.right() - from - 10., TEXT, WHITE)
            });
        });
        let px = |u: f32| (u * self.scale).round() as i32;
        Some((image.ok()?, (px(AROUND + 14.), px(AROUND + HIGH + UNDER))))
    }
}
