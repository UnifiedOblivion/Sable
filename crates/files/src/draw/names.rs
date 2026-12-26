//! The box a file gets its new name in, and the sheet for the names of
//! several files.
use super::{
    bars::{draw_box, draw_field},
    line, marks, over_files, Skin,
};
use crate::{
    batch::{self, Batch, Places, Press, LINE},
    layout::{SMALL, TEXT},
    rename::{NOTE, PAD},
    words, Files, Rect, Spot,
};
use render::{rose, Canvas, Cut, Glyph, InterfaceStyle, Line, TABULAR, WHITE};

/// Between the old names and the new ones.
const ARROW: f32 = 32.;

impl Files {
    pub(super) fn draw_naming(&self, c: &Canvas, s: &Skin) {
        let l = &self.layout;
        let (Some(at), Some(n)) = (l.naming, self.naming()) else {
            return;
        };
        let Some(list) = l.panes.get(self.at_pane()).map(|p| p.list) else {
            return;
        };
        let (paper, s) = (over_files(s), &s.there());
        let _ink = c.pale_scope(paper.light);
        {
            // It scrolls with its file, under the header.
            let _clip = c.clip_scope(list.x, list.y, list.w, list.h);
            // What lies under it is not to be read through it.
            let r = c.pill(at.h);
            c.inked(false, || {
                c.fill(at.x, at.y, at.w, at.h, r, paper.raised, 1.)
            });
            draw_box(c, s, at, true);
            draw_field(c, s, &n.field, "", at.x + PAD, at, self.active)
        }
        if let (Some(note), Some(at)) = (&n.note, l.note) {
            marks::paper(c, paper, at, 6.);
            c.line_of(Line {
                cut: Cut::Middle,
                ..line(note, at.x + 10., at.mid(), at.w - 18., NOTE, WHITE)
            });
        }
    }
    pub(super) fn draw_batch(&self, c: &Canvas, s: &Skin) {
        let (Some(b), Some(l)) = (&self.batch, &self.layout.batch) else {
            return;
        };
        self.draw_over(c, s, &b.sheet, |at, words| {
            let l = l.moved((at.x - l.at.x, at.y - l.at.y));
            let s = &s.there();
            let _ink = c.pale_scope(s.sheet.light);
            c.fade(words, || self.draw_names(c, s, b, &l))
        })
    }
    fn draw_names(&self, c: &Canvas, s: &Skin, b: &Batch, l: &Places) {
        let (x, right) = (l.fields[batch::NAME].x, l.fields[batch::START].right());
        let title = words::rename_many(b.count());
        c.line_of(Line {
            weight: 1 | TABULAR,
            ..line(&title, x, l.at.y + 20., right - x, 14., WHITE)
        });
        for i in batch::WELLS {
            let (at, on) = (l.fields[i], b.at == i);
            if l.labels {
                let y = at.y - 10.;
                c.line_of(line(words::BATCH[i], at.x, y, at.w, SMALL, s.quiet()));
            }
            draw_box(c, s, at, on);
            // Without a word above it the field says itself what it is for.
            let hint = if l.labels { "" } else { words::BATCH[i] };
            let from = at.x + batch::PAD;
            draw_field(c, s, &b.fields[i], hint, from, at, on && self.active)
        }
        self.draw_lines(c, s, b, l, (x, right));
        let foot = l.list.foot();
        c.fill(l.at.x, c.snap(foot), l.at.w, c.px, 0., WHITE, 0.08);
        let mut room = right - x;
        for (what, at, name) in &l.buttons {
            match what {
                Press::Old | Press::Number => self.draw_sign(c, s, *what, *at, name),
                _ => self.draw_button(c, s, (*what, *at, name), b.is_ready()),
            }
            if *what == Press::Cancel {
                room = at.x - x - 12.
            }
        }
        let said = |text: &str, ink: u32| {
            c.line_of(Line {
                weight: TABULAR,
                ..line(text, x, foot + 23., room, TEXT, ink)
            });
        };
        if b.bad > 0 {
            said(&words::clashes(b.bad), rose(s.sheet))
        } else if let Some(note) = &self.note {
            // Whoever writes names looks here, and not at the foot of the window.
            said(note, WHITE)
        }
    }
    /// The old names, and beside each the new one.
    fn draw_lines(&self, c: &Canvas, s: &Skin, b: &Batch, l: &Places, (x, right): (f32, f32)) {
        let list = l.list;
        let _clip = c.clip_scope(list.x, list.y, list.w, list.h);
        let half = (right - x - ARROW) / 2.;
        let red = rose(s.sheet);
        for i in l.rows.clone() {
            let y = list.y + (i as f64 * f64::from(LINE) - b.top) as f32 + LINE / 2.;
            let (old, new, bad) = b.line(i);
            let name = |text: &str, x: f32, w: f32, ink: u32| {
                c.line_of(Line {
                    cut: Cut::Middle,
                    ..line(text, x, y, w, TEXT, ink)
                });
            };
            name(old, x, half, s.quiet());
            let same = old == new;
            let arrow = if same { s.faint() } else { s.quiet() };
            c.glyph_stamp(Glyph::Right, x + half + ARROW / 2. - 6., y - 6., 12., arrow);
            let (from, mut room) = (x + half + ARROW, half);
            if let Some(bad) = bad {
                let why = words::bad_line(bad);
                room -= c.renderer().line_width(why, SMALL, 0) + 12.;
                c.line_of(Line {
                    right: true,
                    ..line(why, from, y, half, SMALL, red)
                });
            }
            let ink = match (bad, same) {
                (Some(_), _) => red,
                (_, true) => s.quiet(),
                _ => WHITE,
            };
            name(new, from, room, ink)
        }
        if let Some(t) = l.thumb {
            let bar = [Press::Thumb, Press::Track(true), Press::Track(false)];
            let near = bar.iter().any(|p| self.over == Some(Spot::Batch(*p)));
            marks::thumb(c, t, near)
        }
    }
    /// A sign the pattern may have, and what it stands for.
    fn draw_sign(&self, c: &Canvas, s: &Skin, what: Press, at: Rect, name: &str) {
        let hot = self.over == Some(Spot::Batch(what));
        if hot {
            marks::face(c, s, at, 0.08)
        }
        let ink = if hot { WHITE } else { s.quiet() };
        c.line_of(line(name, at.x + 7., at.mid(), at.w, SMALL, ink));
    }
    /// One of the two buttons at the foot. What Enter does has the colour of
    /// the style.
    fn draw_button(
        &self,
        c: &Canvas,
        s: &Skin,
        (what, at, name): (Press, Rect, &str),
        ready: bool,
    ) {
        let spot = Some(Spot::Batch(what));
        let first = what == Press::Rename;
        let there = ready || !first;
        let a = match (self.pressed() == spot, self.over == spot) {
            _ if !there => 0.05,
            (true, _) => 0.18,
            (_, true) => 0.13,
            _ => 0.085,
        };
        if first && ready && !s.is(InterfaceStyle::Focus) && c.theme().is_none() {
            c.fill(at.x, at.y, at.w, at.h, c.pill(at.h), s.hue, a + 0.16)
        }
        let ink = if there { WHITE } else { s.quiet() };
        let wide = c.renderer().line_width(name, TEXT, 1);
        let x = at.x + (at.w - wide) / 2.;
        // A theme has one ink, so what cannot be pressed is a faint one there.
        let seen = if there || c.theme().is_none() {
            1.
        } else {
            0.4
        };
        c.fade(seen, || {
            marks::face(c, s, at, a);
            c.line_of(Line {
                weight: 1,
                ..line(name, x, at.mid(), wide + 1., TEXT, ink)
            });
        });
        if self.batch_stop() == Some(what) && self.active {
            marks::ring(c, s, at)
        }
    }
}
