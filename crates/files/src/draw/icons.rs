//! The files of a folder as pictures, in a grid.
use super::{marks, rows::Inks, Skin};
use crate::{
    choices::LINK,
    grid::LINE,
    tile::{self, Tile},
    Files, Folder, PaneLayout, Part, Spot,
};
use platform_win::listing::{ALWAYS, AWAY, FOLDER, HERE};
use render::{mix, Canvas, Glyph, InterfaceStyle, Line, WHITE};

impl Files {
    pub(super) fn draw_tiles(
        &self,
        c: &Canvas,
        s: &Skin,
        i: usize,
        f: &Folder,
        l: &PaneLayout,
        dim: f32,
    ) {
        self.draw_plates(c, s, i, f, l);
        for (row, tile) in l.rows.clone().zip(&l.tiles) {
            let Some(entry) = f.entry(row) else { continue };
            let inks = self.inks(c, s, f, entry, dim);
            let _own = inks.on_theme.then(|| c.pale_scope(false));
            self.draw_picture(c, s, i, (f, entry), tile, inks);
            self.draw_words(c, s, (f, entry), tile, inks)
        }
    }
    /// What lies under the files: the one the pointer is on, and those that
    /// are chosen.
    fn draw_plates(&self, c: &Canvas, s: &Skin, i: usize, f: &Folder, l: &PaneLayout) {
        let mine = i == self.at_pane();
        let active = self.active && mine;
        let light = self.pointer.filter(|_| mine && !self.by_keys);
        let over = match self.over {
            Some(Spot::Row(p, row) | Spot::Beside(p, row)) if p == i => Some(row),
            _ => None,
        };
        let over = over.filter(|_| self.band().is_none());
        let by_keys = active && self.by_keys && self.part == Part::List && f.on_head.is_none();
        for (row, tile) in l.rows.clone().zip(&l.tiles) {
            let Some(entry) = f.entry(row) else { continue };
            let chosen = f.chosen.has(entry);
            if chosen {
                let mut at = tile.at;
                if f.chosen.count() == 1 {
                    let (x, y) = self.panes()[i].slid(f.place(&self.grid(i), row), self.now);
                    (at.x, at.y) = (at.x + x, at.y + y)
                }
                let light = light.filter(|p| at.grown(40.).has(*p));
                marks::chosen(c, s, at, (at.h, 6.), light, active)
            } else if over == Some(row) {
                self.draw_hover(c, s, tile.at)
            }
            if by_keys && f.cursor == Some(entry) && !(chosen && f.chosen.count() == 1) {
                marks::cursor(c, s, tile.at, active)
            }
        }
    }
    fn draw_picture(
        &self,
        c: &Canvas,
        s: &Skin,
        i: usize,
        (f, entry): (&Folder, u32),
        tile: &Tile,
        inks: Inks,
    ) {
        let size = self.panes()[i].shape.icon(self.row);
        let of = tile.picture;
        let (x, y) = (of.x + (of.w - size) / 2., of.y + (of.h - size) / 2.);
        let mut foot = (x + size, y + size);
        let picture = f.pictures.get(&entry);
        let there = picture.and_then(|p| Some((p, p.place(of, self.scale)?)));
        let part = there.map_or(0., |p| p.0.part(self.now));
        if part < 1. {
            // It goes as the picture comes over it.
            let alpha = inks.alpha * (1. - part);
            self.draw_icon(c, s, i, (f, entry), (x, y, size), Inks { alpha, ..inks })
        }
        if let Some((picture, at)) = there {
            if let Some(image) = &picture.image {
                marks::picture(c, s, (image, picture.ground), at, inks.alpha * part)
            }
            foot = (at.right().max(x + 20.), at.foot())
        }
        let e = entry as usize;
        if f.list.is(e, AWAY | HERE | ALWAYS) {
            // At the foot of the icon, on a plate of the sheet's own colour,
            // so it is seen on any. It leaves most of a small one free.
            let over = (size * 0.3).min(16.);
            let (x, y) = (foot.0 - over, foot.1 - over);
            let r = if s.is(InterfaceStyle::Dither) {
                0.
            } else {
                10.
            };
            let ink = if inks.on_theme {
                inks.loud
            } else {
                c.inked(false, || c.fill(x, y, 20., 20., r, s.sheet.base, 0.86));
                mix(s.quiet(), WHITE, 0.4)
            };
            marks::cloud(c, s, &f.list, e, (x + 3., y + 3.), ink)
        }
    }
    pub(super) fn draw_icon(
        &self,
        c: &Canvas,
        s: &Skin,
        i: usize,
        (f, entry): (&Folder, u32),
        (x, y, size): (f32, f32, f32),
        inks: Inks,
    ) {
        let e = entry as usize;
        if f.list.is(e, FOLDER) {
            if self.draw_own_folder(c, (f, entry), (x, y), size, inks.alpha) {
                return;
            }
            if c.theme().is_some() {
                // In the colour of its name, on the highlight too.
                return c.fade(inks.alpha, || {
                    c.glyph_stamp(Glyph::Folder, x, y, size, inks.loud)
                });
            }
            return marks::folder(c, s, x, y, size, inks.alpha);
        }
        let shared = self.shared.borrow();
        let ending = f.list.extension(f.list.kind(e));
        let px = self.px_of(self.panes()[i].shape);
        let own = f.icons.get(&entry).and_then(Option::as_ref);
        let kind = || shared.kinds.of(ending, px)?.icon.as_ref();
        if let Some(icon) = own.or_else(kind) {
            marks::icon(c, icon, (x, y), size, inks.alpha);
            if ending == LINK {
                marks::arrow(c, (x, y), size, inks.alpha)
            }
        }
    }
    fn draw_words(&self, c: &Canvas, s: &Skin, (f, entry): (&Folder, u32), t: &Tile, inks: Inks) {
        if f.naming.as_ref().is_some_and(|n| n.entry == entry) {
            // Its new name is being written there.
            return;
        }
        let (name, hides) = tile::told(f.title(entry));
        let lines = Tile::lines(&name, t.split);
        let filter = f.filter.trim();
        let mut found = [false; 2];
        for (i, text) in lines.into_iter().enumerate().filter(|l| !l.1.is_empty()) {
            let (x, y) = t.line_at(i);
            let line = Line {
                x,
                y,
                ink: inks.loud,
                ..tile::line(text, Tile::room(t.at))
            };
            found[i] = !filter.is_empty() && self.draw_match(c, s, filter, line)
        }
        let any = found.contains(&true);
        for (i, text) in lines.into_iter().enumerate() {
            if text.is_empty() || found[i] {
                continue;
            }
            let (x, y) = t.line_at(i);
            c.line_of(Line {
                x,
                y,
                // What the filter found stands out from the rest.
                ink: if any { inks.unfound(s) } else { inks.loud },
                ..tile::line(text, Tile::room(t.at))
            });
        }
        if let Some(tag) = hides.then(|| tile::tag(f, entry)).flatten() {
            let (x, y) = t.line_at(1);
            marks::ending(c, &tag, (x, y), t.wide[1], LINE)
        }
        if let Some(way) = f.found_in(entry) {
            let (x, y) = t.way_at();
            c.line_of(Line {
                x,
                y,
                ink: inks.quiet,
                ..tile::way_line(&way, Tile::room(t.at))
            });
        }
    }
}
