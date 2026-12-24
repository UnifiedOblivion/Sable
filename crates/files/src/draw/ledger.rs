//! The sheet with what a job asks, or has to tell.
use super::{line, marks, over_files, Skin};
use crate::{
    layout::{SMALL, TEXT},
    ledger::{Act, Does, Ledger, Pick, Places, Press, PICTURE},
    tile::told,
    words, Files, Rect, Spot,
};
use platform_win::listing::{Moment, FOLDER};
use render::{mix, rose, Canvas, Cut, Glyph, InterfaceStyle, Line, TABULAR, WHITE};

/// What a button looks like just now.
#[derive(Clone, Copy, Default)]
struct Face {
    /// It is the answer that was given, or what Enter does.
    on: bool,
    /// It cannot be pressed yet.
    off: bool,
    /// What it does cannot be taken back.
    danger: bool,
    focus: bool,
    size: f32,
}
impl Files {
    pub(super) fn draw_ledger(&self, c: &Canvas, s: &Skin) {
        let (Some(b), Some(l)) = (&self.ledger, &self.layout.ledger) else {
            return;
        };
        self.draw_over(c, s, &b.sheet, |at, words| {
            let l = l.moved((at.x - l.at.x, at.y - l.at.y));
            let paper = over_files(s);
            let s = &s.there();
            let _ink = c.pale_scope(paper.light);
            c.fade(words, || self.draw_asked(c, s, b, &l))
        })
    }
    fn draw_asked(&self, c: &Canvas, s: &Skin, b: &Ledger, l: &Places) {
        c.line_of(Line {
            weight: 1 | TABULAR,
            cut: Cut::Middle,
            ..line(
                &b.say.title,
                l.title.x,
                l.title.mid(),
                l.title.w,
                14.,
                WHITE,
            )
        });
        {
            let list = l.list;
            let _clip = c.clip_scope(list.x, list.y, list.w, list.h);
            for i in l.rows.clone() {
                self.draw_asked_row(c, s, b, l, i)
            }
            for button in &l.buttons {
                if let Some(Press::Act(row, k)) = button.press {
                    let act = &b.say.rows[row].acts[k].0;
                    let picked = b.picked(row);
                    let face = Face {
                        on: picked.is_some_and(|p| *act == Act::Pick(p)),
                        danger: *act == Act::Pick(Pick::Yes),
                        size: 12.,
                        ..Default::default()
                    };
                    self.draw_press(c, s, (Press::Act(row, k), button.at, &button.name), face)
                }
            }
            if let Some(t) = l.thumb {
                let bar = [Press::Thumb, Press::Track(true), Press::Track(false)];
                let near = bar.iter().any(|p| self.over == Some(Spot::Ledger(*p)));
                let (w, a) = if near { (6., 0.5) } else { (3., 0.2) };
                c.fill(t.right() - w, t.y, w, t.h, w / 2., WHITE, a)
            }
        }
        let strong = s.body.contrast || c.theme().is_some();
        let a = if strong { 0.4 } else { 0.08 };
        for y in [l.list.y, l.list.foot()] {
            c.fill(l.at.x, c.snap(y), l.at.w, c.px, 0., WHITE, a)
        }
        if let Some(at) = l.all {
            c.line_of(line(words::FOR_ALL, at.x, at.mid(), at.w, TEXT, s.quiet()));
        }
        let foot = b.foot();
        for button in &l.buttons {
            let Some(Press::Foot(i)) = button.press else {
                continue;
            };
            let Some((does, _)) = foot.get(i) else {
                continue;
            };
            let ready = b.undecided() == 0;
            let face = Face {
                on: *does == Does::Go && ready,
                off: *does == Does::Go && !ready,
                danger: matches!(does, Does::One(Pick::Yes) | Does::All(Pick::Yes)),
                focus: b.stop == i + 1,
                size: TEXT,
            };
            self.draw_press(c, s, (Press::Foot(i), button.at, &button.name), face)
        }
    }
    fn draw_asked_row(&self, c: &Canvas, s: &Skin, b: &Ledger, l: &Places, i: usize) {
        let row = b.whole(l, i);
        let at = Rect::new(row.x + 6., row.y + 2., row.w - 12., row.h - 4.);
        let here = b.stop == 0 && b.at == i;
        if here && self.active {
            marks::cursor(c, s, at, true)
        } else if self.over == Some(Spot::Ledger(Press::Row(i))) {
            self.draw_hover(c, s, at)
        }
        let r = &b.say.rows[i];
        let name = b.name(l, i, row);
        let (text, _) = told(r.name.as_str().into());
        let y = name.mid();
        // The names of the files say the most, so they are never cut at the
        // end: that is where files differ.
        let up = if r.more.is_empty() { 0. } else { 9. };
        c.line_of(Line {
            cut: Cut::Middle,
            ..line(&text, name.x, y - up, name.w, TEXT, WHITE)
        });
        if up > 0. {
            c.line_of(Line {
                cut: Cut::End,
                ..line(&r.more, name.x, y + up, name.w, SMALL, s.quiet())
            });
        }
        let Some(two) = r.two else { return };
        let marks = b.marks(i);
        for (k, at) in b.sides(l, row).into_iter().enumerate() {
            self.draw_side_of(c, s, b, (two[k], marks[k]), k == 0, at)
        }
    }
    /// One of the two files: its picture, its size and its day, and what it
    /// has more of than the other one.
    fn draw_side_of(
        &self,
        c: &Canvas,
        s: &Skin,
        b: &Ledger,
        (entry, (newer, larger)): (u32, (bool, bool)),
        comes: bool,
        at: Rect,
    ) {
        let (list, e) = (&b.say.list, entry as usize);
        let square = Rect::new(at.x, at.mid() - PICTURE / 2., PICTURE, PICTURE);
        let shared = self.shared.borrow();
        let folder = list.is(e, FOLDER);
        let picture = b.picture(entry);
        let place =
            picture.and_then(|p| Some((p, p.image.as_ref()?, p.place(square, self.scale)?)));
        let small = Rect::new(square.x + 8., square.y + 8., 24., 24.);
        if let Some((p, image, at)) = place {
            marks::picture(c, s, (image, p.ground), at, p.part(self.now))
        } else if folder {
            marks::folder(c, s, small.x, small.y, small.w, 1.)
        } else {
            let ending = list.extension(list.kind(e));
            match shared.kinds.of(ending, self.icon_px()) {
                Some(kind) if kind.icon.is_some() => {
                    let size = self.row.icon();
                    let to = (
                        square.x + (PICTURE - size) / 2.,
                        square.y + (PICTURE - size) / 2.,
                    );
                    marks::icon(c, kind.icon.as_ref().expect("asked"), to, size, 1.)
                }
                _ => c.glyph_stamp(Glyph::File, small.x, small.y, small.w, s.quiet()),
            }
        }
        let (x, w) = (at.x + PICTURE + 8., at.w - PICTURE - 8.);
        let y = at.mid();
        let label = if comes { words::COMES } else { words::THERE };
        c.line_of(line(label, x, y - 8., w, SMALL, s.quiet()));
        let mut from = x + c.renderer().line_width(label, SMALL, 0) + 8.;
        // What it has more of stands beside it, in the colour of the style.
        let hue = if s.is(InterfaceStyle::Focus) || c.theme().is_some() {
            WHITE
        } else {
            mix(s.hue, WHITE, if s.sheet.light { 0. } else { 0.35 })
        };
        for (on, name) in [(newer, words::NEWER), (larger, words::LARGER)] {
            let wide = c.renderer().line_width(name, SMALL, 1);
            if on && from + wide <= x + w {
                c.line_of(Line {
                    weight: 1,
                    ..line(name, from, y - 8., wide + 1., SMALL, hue)
                });
                from += wide + 6.
            }
        }
        let mut text = String::new();
        if folder {
            text.push_str(words::FOLDER)
        } else if list.time(e) > 0 || list.size(e) > 0 {
            words::size(list.size(e), &mut text);
            text.push_str(", ")
        }
        if !folder && list.time(e) > 0 {
            let m = Moment::of(list.time(e));
            words::moment(m, self.today, shared.day_first, shared.whole_day, &mut text)
        }
        c.line_of(Line {
            weight: TABULAR,
            ..line(&text, x, y + 8., w, 12., WHITE)
        });
    }
    fn draw_press(&self, c: &Canvas, s: &Skin, (what, at, name): (Press, Rect, &str), f: Face) {
        let spot = Some(Spot::Ledger(what));
        let a = match (self.pressed() == spot, self.over == spot) {
            _ if f.off => 0.05,
            (true, _) => 0.18,
            (_, true) => 0.13,
            _ if matches!(what, Press::Act(..)) => 0.045,
            _ => 0.085,
        };
        let r = c.pill(at.h);
        let theme = c.theme();
        // A little apart from its neighbour, without less to press.
        let at = match what {
            Press::Act(..) => Rect::new(at.x + 1.5, at.y, at.w - 3., at.h),
            _ => at,
        };
        if let (true, Some(t)) = (f.on, theme) {
            c.inked(false, || {
                c.fill(at.x, at.y, at.w, at.h, 0., t.highlight, 1.)
            })
        } else {
            if f.on {
                let hue = if f.danger { rose(s.sheet) } else { s.hue };
                let own = !s.is(InterfaceStyle::Focus) || f.danger;
                let (ink, more) = if own { (hue, 0.34) } else { (WHITE, 0.2) };
                c.fill(at.x, at.y, at.w, at.h, r, ink, a + more)
            }
            marks::face(c, s, at, a)
        }
        let _own = theme.filter(|_| f.on).map(|_| c.pale_scope(false));
        let ink = match (f.on, theme, f.danger) {
            (true, Some(t), _) => t.chosen,
            _ if f.off => s.quiet(),
            (false, None, true) => rose(s.sheet),
            _ => WHITE,
        };
        let wide = c.renderer().line_width(name, f.size, 1).min(at.w - 8.);
        let seen = if f.off && theme.is_some() { 0.4 } else { 1. };
        c.fade(seen, || {
            c.line_of(Line {
                weight: 1,
                ..line(
                    name,
                    at.x + (at.w - wide) / 2.,
                    at.mid(),
                    wide + 1.,
                    f.size,
                    ink,
                )
            });
        });
        if f.focus && self.active {
            marks::ring(c, s, at)
        }
    }
}
