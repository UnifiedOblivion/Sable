//! How a file that is looked at is drawn: its name and what is known of it on
//! top, and what is in it below.
use super::{
    archive::{lit, Item, CONTENTS, NOT_ALL, SIDE},
    *,
};
use crate::draw::{line, marks, Skin};
use render::{mix, Canvas, Cut, Glyph, InterfaceStyle, Line, TABULAR, WHITE};

/// The icon of a file nothing else can be shown of, and that of a folder.
pub const ICON: f32 = 96.;
const FOLDER: f32 = 56.;
/// A line of a ZIP this wide has room for how much is in a folder as well.
const ROOMY: f32 = 260.;

impl View {
    /// `by` is how far it is still from its place while what it lies on is on
    /// its way, and `over` what the pointer is on.
    pub fn draw(&self, c: &Canvas, s: &Skin, by: (f32, f32), over: Option<Press>) {
        let s = &s.there();
        let _ink = c.pale_scope(s.sheet.light);
        let moved = |r: Rect| Rect::new(r.x + by.0, r.y + by.1, r.w, r.h);
        let (at, inner) = (moved(self.at), moved(self.inner));
        let Some(facts) = &self.facts else {
            return centre(c, inner, inner.mid(), words::NOTHING_CHOSEN, 13., s.quiet());
        };
        let y = at.y + INSET - 4. + 10.;
        c.line_of(Line {
            weight: 1,
            cut: Cut::Middle,
            ..line(&facts.name, inner.x, y, inner.w - self.aside, NAME, WHITE)
        });
        for (i, said) in self.said.iter().enumerate() {
            let y = y + 10. + LINE * (i as f32 + 0.5) + 1.;
            c.line_of(Line {
                weight: TABULAR,
                ..line(said, inner.x, y, inner.w, SMALL, s.quiet())
            });
        }
        let _clip = c.clip_scope(at.x, inner.y, at.w, inner.h);
        if let Some(step) = self.step_in() {
            return self.draw_away(c, s, inner, (moved(self.button()), step), over);
        }
        let Some(body) = &self.body else {
            if self.now - self.since >= PATIENCE {
                centre(c, inner, inner.mid(), words::LOOKING, 13., s.quiet())
            }
            return;
        };
        let part = if self.at_once {
            1.
        } else {
            ((self.now - self.came) / FADE).clamp(0., 1.) as f32
        };
        c.fade(part, || match body {
            Body::Picture { image, of, .. } => {
                let grows = of.is_none_or(|of| of.0 > image.width);
                let at = placed(image, inner, self.scale, grows);
                marks::picture(c, s, (image, self.ground), at, 1.)
            }
            Body::Text(text) => self.draw_text(c, s, inner, text),
            Body::Folder(summary) => self.draw_folder(c, s, inner, summary),
            Body::Archive(_) => self.draw_archive(c, s, by, over),
            Body::Pages(_) => self.draw_pages(c, s, by),
            Body::Icon(icon, _) => {
                let y = inner.y + (inner.h - ICON) * 0.42;
                let x = inner.x + (inner.w - ICON) / 2.;
                match icon {
                    Some(icon) => {
                        let size = icon.width as f32 / self.scale;
                        let gap = (ICON - size) / 2.;
                        marks::icon(c, icon, (x + gap, y + gap), size, 1.)
                    }
                    None => c.glyph_stamp(Glyph::File, x + 20., y + 20., 56., s.quiet()),
                }
            }
        });
        if let Some(t) = self.thumb().map(moved) {
            let near = matches!(over, Some(Press::Thumb | Press::Track(_)));
            marks::thumb(c, t, near)
        }
    }
    fn draw_away(
        &self,
        c: &Canvas,
        s: &Skin,
        at: Rect,
        (button, step): (Rect, &str),
        over: Option<Press>,
    ) {
        let closed = self.is_closed();
        let mark = if closed { Glyph::Network } else { Glyph::Cloud };
        let (x, y) = (at.x + (at.w - 48.) / 2., button.y - 96.);
        c.glyph_stamp(mark, x, y, 48., s.quiet());
        let (title, ink) = match (self.fetching, self.failed) {
            _ if closed => (words::ON_NETWORK, s.quiet()),
            (true, _) => (words::FETCHING, WHITE),
            (_, true) => (words::NOT_FETCHED, WHITE),
            _ => (words::ONLY_ONLINE, s.quiet()),
        };
        centre(c, at, button.y - 24., title, 13., ink);
        if self.fetching {
            return;
        }
        let a = if over == Some(Press::Fetch) {
            0.13
        } else {
            0.085
        };
        marks::face(c, s, button, a);
        centre(c, button, button.mid(), step, 13., WHITE)
    }
    fn draw_text(&self, c: &Canvas, s: &Skin, at: Rect, text: &Script) {
        let beside = self.beside(text);
        // A theme has one ink for words.
        let one = c.theme().is_some() || s.body.contrast;
        let plain = mix(s.quiet(), WHITE, 0.72);
        let ink = |ink: Ink| match (ink, s.body.style) {
            _ if one => plain,
            (Ink::Remark, _) => s.quiet(),
            // It has no colours: what the language says steps forward.
            (Ink::Word, InterfaceStyle::Focus) => WHITE,
            (Ink::Value, InterfaceStyle::Focus) => mix(s.quiet(), WHITE, 0.4),
            (Ink::Word, _) => readable(s, s.hue),
            (Ink::Value, _) => readable(s, GREEN),
        };
        let mut number = String::new();
        for i in self.rows_seen() {
            let row = self.rows[i];
            let y = at.y + (i as f64 * ROW as f64 - self.top) as f32 + ROW / 2.;
            if text.code && row.line > 0 {
                use std::fmt::Write;
                number.clear();
                let _ = write!(number, "{}", row.line);
                c.line_of(Line {
                    weight: 2,
                    right: true,
                    ..line(&number, at.x, y, beside - 14., LETTERS, s.faint())
                });
            }
            let mut x = at.x + beside + row.indent as f32 * self.letter;
            let mut put = |from: u32, to: u32, ink: u32| {
                let piece = &text.text[from as usize..to as usize];
                if piece.is_empty() {
                    return;
                }
                let wide = c.line_of(Line {
                    weight: 2,
                    ..line(piece, x, y, at.right() + INSET - x, LETTERS, ink)
                });
                x += if piece.is_ascii() {
                    piece.len() as f32 * self.letter
                } else {
                    wide
                }
            };
            let mut done = row.from;
            for (from, to, what) in text.marked(row) {
                let (from, to) = ((*from).max(row.from), (*to).min(row.to));
                put(done, from, plain);
                put(from, to, ink(*what));
                done = to
            }
            put(done, row.to, plain)
        }
    }
    fn draw_folder(&self, c: &Canvas, s: &Skin, at: Rect, of: &Summary) {
        marks::folder(c, s, at.x, at.y + 4., FOLDER, 1.);
        let (x, w) = (at.x + FOLDER + 16., at.w - FOLDER - 16.);
        let [there, below] = words::folder(of);
        c.line_of(Line {
            weight: 1 | TABULAR,
            ..line(&there, x, at.y + 22., w, 15., WHITE)
        });
        c.line_of(Line {
            weight: TABULAR,
            ..line(&below, x, at.y + 44., w, SMALL, s.quiet())
        });
        if of.newest.is_empty() {
            return;
        }
        let mut y = at.y + FOLDER + 34.;
        c.line_of(line(words::NEWEST, at.x, y, at.w, SMALL, s.quiet()));
        for (name, time, folder) in &of.newest {
            y += 26.;
            let when = self.moment(*time);
            let room = c.renderer().line_width(&when, SMALL, TABULAR);
            if *folder {
                marks::folder(c, s, at.x, y - 8., 16., 1.)
            } else {
                c.glyph_stamp(Glyph::File, at.x, y - 8., 16., s.quiet())
            }
            c.line_of(Line {
                cut: Cut::Middle,
                ..line(
                    // A mark that turns letters round must not make a
                    // program look like a letter.
                    &crate::tile::told(name.to_string_lossy()).0,
                    at.x + 26.,
                    y,
                    at.w - 26. - room - 16.,
                    13.,
                    WHITE,
                )
            });
            c.line_of(Line {
                weight: TABULAR,
                right: true,
                ..line(&when, at.x, y, at.w, SMALL, s.quiet())
            });
        }
    }
    fn draw_archive(&self, c: &Canvas, s: &Skin, by: (f32, f32), over: Option<Press>) {
        let Some(inside) = &self.inside else { return };
        let moved = |r: Rect| Rect::new(r.x + by.0, r.y + by.1, r.w, r.h);
        if inside.has_way() {
            self.draw_way(c, s, inside, by, over)
        }
        let room = moved(self.rolls());
        let _clip = c.clip_scope(room.x - SIDE, room.y, room.w + 2. * SIDE, room.h);
        let (part, far) = self.comes();
        c.fade(part, || {
            let slid = |r: Rect| Rect { x: r.x + far, ..r };
            if let Some(nothing) = inside.nothing() {
                return centre(c, slid(room), room.mid(), nothing, 13., s.quiet());
            }
            for k in self.members_seen() {
                let (n, at) = (inside.rows()[k], slid(moved(self.member_at(k))));
                let hot = over == Some(Press::Member(n));
                draw_member(c, s, at, inside.item(n), hot, !inside.is_cut())
            }
            if inside.is_cut() {
                let at = slid(moved(self.member_at(inside.rows().len())));
                let (x, w) = (at.x + 26., at.w - 26.);
                c.line_of(line(NOT_ALL, x, at.mid(), w, SMALL, s.quiet()));
            }
        })
    }
    /// Where one is in a ZIP, with the way back, and how much lies there.
    fn draw_way(&self, c: &Canvas, s: &Skin, inside: &Inside, by: (f32, f32), over: Option<Press>) {
        let moved = |r: Rect| Rect::new(r.x + by.0, r.y + by.1, r.w, r.h);
        let at = moved(self.way_at());
        let y = at.mid();
        let wide = |t: &str, size: f32, weight: u8| c.renderer().line_width(t, size, weight);
        let mut right = at.right();
        if !inside.is_cut() && !inside.rows().is_empty() {
            let said = words::items(inside.rows().len());
            c.line_of(Line {
                weight: TABULAR,
                right: true,
                ..line(&said, at.x, y, at.w, SMALL, s.quiet())
            });
            right -= wide(&said, SMALL, TABULAR) + 12.
        }
        let mut names = inside.names();
        let Some(name) = names.pop() else {
            c.line_of(line(CONTENTS, at.x, y, right - at.x, SMALL, s.quiet()));
            return;
        };
        let hot = over == Some(Press::Out);
        if hot {
            marks::face(c, s, moved(self.out_at()), 0.08)
        }
        let ink = if hot { WHITE } else { s.quiet() };
        c.glyph_stamp(Glyph::Left, at.x, y - 8., 16., ink);
        let mut x = at.x + 26.;
        // The folders around it, where there is room for all of them.
        if !names.is_empty() {
            let before = format!("{} \u{203a}", names.join(" \u{203a} "));
            let far = wide(&before, 13., 0) + 5.;
            if far + wide(&name, 13., 1) <= right - x {
                c.line_of(line(&before, x, y, far, 13., s.quiet()));
                x += far
            }
        }
        c.line_of(Line {
            weight: 1,
            cut: Cut::Middle,
            ..line(&name, x, y, right - x, 13., WHITE)
        });
    }
    fn draw_pages(&self, c: &Canvas, s: &Skin, by: (f32, f32)) {
        // Paper is white in every style, and so is what is written on it.
        for (n, at) in self.pages_seen() {
            let (x, y) = (c.snap(at.x + by.0), c.snap(at.y + by.1));
            let r = if s.is(InterfaceStyle::Dither) { 0. } else { 2. };
            {
                let _own = c.own_colours();
                c.fill(x, y, at.w, at.h, r, 0xffffff, 1.);
            }
            if let Some(Some(image)) = self.pages.get(&n) {
                let k = at.w / image.width as f32;
                let exact = (k * self.scale - 1.).abs() < 0.01;
                let k = if exact { 1. / self.scale } else { k };
                let (w, h) = (image.width as f32 * k, image.height as f32 * k);
                let _own = c.own_colours();
                c.framed_image_arc(image, (x, y, w, h), r, 0, 0.14)
            }
        }
    }
}
/// A file or a folder in a ZIP. A folder can be gone into, so it lights up more
/// and has an arrow. `whole` says that all that is in it is known.
fn draw_member(c: &Canvas, s: &Skin, at: Rect, of: &Item, hot: bool, whole: bool) {
    if hot {
        marks::face(c, s, lit(at), if of.folder { 0.08 } else { 0.045 })
    }
    let (y, mut right, mut said) = (at.mid(), at.right(), String::new());
    if of.folder {
        marks::folder(c, s, at.x, y - 8., 16., 1.);
        let ink = if hot { WHITE } else { s.quiet() };
        c.glyph_stamp(Glyph::Right, right - 12., y - 6., 12., ink);
        right -= 18.;
        if whole && at.w >= ROOMY {
            said = words::items(of.all.len())
        }
    } else {
        c.glyph_stamp(Glyph::File, at.x, y - 8., 16., s.quiet());
        words::size(of.size, &mut said)
    }
    let wide = c.renderer().line_width(&said, SMALL, TABULAR);
    c.line_of(Line {
        weight: TABULAR,
        right: true,
        ..line(&said, at.x, y, right - at.x, SMALL, s.quiet())
    });
    let x = at.x + 26.;
    c.line_of(Line {
        cut: Cut::Middle,
        ..line(&of.called(), x, y, right - wide - 12. - x, 13., WHITE)
    });
}
/// Texts and numbers in code.
const GREEN: u32 = 0x4fb286;
/// A colour as an ink that can be read on the sheet.
fn readable(s: &Skin, hue: u32) -> u32 {
    let far = if s.sheet.light { 0 } else { WHITE };
    mix(hue, far, if s.sheet.light { 0.42 } else { 0.38 })
}
/// Where a picture stands in its room: in the middle, a pixel for a pixel, or
/// as large as fits where one that is made for more room is on its way.
fn placed(image: &Image, room: Rect, scale: f32, grows: bool) -> Rect {
    let (w, h) = (image.width as f32 / scale, image.height as f32 / scale);
    let k = (room.w / w).min(room.h / h);
    // A hair less than one is only what was cut off to whole pixels.
    let k = if k > 0.99 && (!grows || k < 1.01) {
        1.
    } else {
        k
    };
    let (w, h) = (w * k, h * k);
    let whole = |v: f32| (v * scale).round() / scale;
    let x = whole(room.x + (room.w - w) / 2.);
    // In a pane that is higher than wide it hangs below its name.
    let down = if room.h > room.w { 0. } else { 0.5 };
    Rect::new(x, whole(room.y + (room.h - h) * down), w, h)
}
/// A line in the middle of its room.
fn centre(c: &Canvas, at: Rect, y: f32, text: &str, size: f32, ink: u32) {
    let w = c.renderer().line_width(text, size, 0).min(at.w);
    c.line_of(line(text, at.x + (at.w - w) / 2., y, w + 1., size, ink));
}

#[test]
fn a_picture_stands_a_pixel_for_a_pixel_in_the_middle() {
    let image = |width, height| Image {
        width,
        height,
        pixels: vec![],
    };
    let room = Rect::new(10., 20., 400., 300.);
    // Below its name where the room is a high one.
    let high = Rect { h: 900., ..room };
    assert_eq!(placed(&image(400, 300), high, 1., false).y, 20.);
    // One that was made for this room, at a hundred and fifty percent.
    let at = placed(&image(600, 400), room, 1.5, true);
    assert!((at.w - 400.).abs() < 0.01 && (at.x - 10.).abs() < 0.01);
    // A small one is not blown up.
    let at = placed(&image(30, 30), room, 1., false);
    assert_eq!((at.x, at.y, at.w), (195., 155., 30.));
    // One for less room than there is now grows until the next one comes.
    assert_eq!(placed(&image(200, 150), room, 1., true).w, 400.);
    assert_eq!(placed(&image(800, 600), room, 1., false).h, 300.)
}
