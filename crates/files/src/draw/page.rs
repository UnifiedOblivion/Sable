//! Home and This PC: tiles for the pinned folders and the drives, and rows
//! for what was used last, on the sheet the files are read on.
use super::{line, marks, Skin};
use crate::{layout::TEXT, page::ending, words, Cell, Files, PaneLayout, Rect, Section, Spot};
use platform_win::listing::{Drive, DriveKind, Moment};
use render::{mix, Canvas, Cut, Glyph, InterfaceStyle, Line, TABULAR, WHITE};
use std::path::Path;

/// The inks of a tile: for its name, and for what is said beside that.
#[derive(Clone, Copy)]
struct Inks {
    loud: u32,
    quiet: u32,
    /// How much of its marks is seen.
    alpha: f32,
}
impl Files {
    pub(super) fn draw_page(&self, c: &Canvas, s: &Skin, i: usize, l: &PaneLayout) {
        let list = l.list;
        let _clip = c.clip_scope(list.x, list.y, list.w, list.h);
        let seen = |at: &Rect| at.foot() > list.y && at.y < list.foot();
        for (section, at) in l.heads.iter().filter(|h| seen(&h.1)) {
            let name = match section {
                Section::Pinned => words::PINNED,
                Section::Drives => words::DRIVES,
                Section::Used => words::USED,
            };
            c.line_of(line(name, at.x, at.y + 15., at.w, 12., s.quiet()));
        }
        let on = self.cell_on(i);
        // Two panes: the one without the keyboard steps back.
        let away = i != self.at_pane() && self.panes().len() > 1;
        for (k, cell) in l.cells.iter().enumerate().filter(|(_, c)| seen(&c.at)) {
            let chosen = on == Some(k);
            self.draw_plate(c, s, (i, k), cell, chosen);
            let theme = c.theme().filter(|_| chosen);
            // On a theme's highlight there is one colour for words.
            let _own = theme.map(|_| c.pale_scope(false));
            let (loud, quiet) = match theme {
                Some(t) => (t.chosen, t.chosen),
                None if chosen => (WHITE, mix(s.quiet(), WHITE, 0.4)),
                None if away => (s.quiet(), mix(s.quiet(), 0, 0.2)),
                None => (WHITE, s.quiet()),
            };
            let inks = Inks {
                loud,
                quiet,
                alpha: if away { 0.72 } else { 1. },
            };
            match cell.section {
                Section::Pinned => self.draw_pinned(c, s, cell, inks),
                Section::Drives => self.draw_disk(c, s, (i, k), cell, inks),
                Section::Used => self.draw_used(c, s, cell, inks),
            }
        }
        self.draw_thumb(c, i, l)
    }
    /// What a tile stands on. A row has nothing under it until it is chosen.
    fn draw_plate(&self, c: &Canvas, s: &Skin, spot: (usize, usize), cell: &Cell, chosen: bool) {
        let at = cell.at;
        let (i, k) = spot;
        if chosen {
            let near = |p: &(f32, f32)| at.grown(40.).has(*p) && !self.by_keys;
            let light = self.pointer.filter(near).filter(|_| i == self.at_pane());
            let active = self.active && i == self.at_pane();
            // The print of Dither ends where the words begin.
            let words = if cell.section == Section::Used {
                28.
            } else {
                48.
            };
            return marks::chosen(c, s, at, (at.h, words), light, active);
        }
        let hot = matches!(self.over, Some(Spot::Cell(p, n) | Spot::Out(p, n)) if (p, n) == spot);
        if cell.section != Section::Used {
            let r = marks::corner(c, s, at.h);
            let (x, y, w, h) = (c.snap(at.x), at.y, at.w, at.h);
            match (s.body.style, c.theme()) {
                (_, Some(_)) => c.ring(x, y, w, h, 0., WHITE, 0.5, c.px),
                (InterfaceStyle::Sable, _) => {
                    c.fill(x, y, w, h, r, WHITE, 0.035);
                    c.ring(x, y, w, h, r, WHITE, 0.055, c.px)
                }
                (InterfaceStyle::Dither, _) => {
                    let a = if s.body.contrast { 0.4 } else { 0.11 };
                    c.ring(x, c.snap(y), w, h, 0., WHITE, a, c.px)
                }
                // Plain paper: the marks and the words stand by themselves.
                (InterfaceStyle::Focus, _) if s.body.contrast => {
                    c.ring(x, y, w, h, r, WHITE, 0.4, c.px)
                }
                (InterfaceStyle::Focus, _) => {}
            }
        }
        let _ = k;
        if hot {
            self.draw_hover(c, s, at)
        }
    }
    fn draw_pinned(&self, c: &Canvas, s: &Skin, cell: &Cell, inks: Inks) {
        let at = cell.at;
        const MARK: f32 = 28.;
        let (x, y) = (at.x + 12., at.mid() - MARK / 2.);
        if self.draw_own(c, &cell.path, (x, y), MARK, inks.alpha) {
        } else if c.theme().is_some() {
            c.glyph_stamp(Glyph::Folder, x, y, MARK, inks.loud)
        } else {
            marks::folder(c, s, x, y, MARK, inks.alpha)
        }
        let (x, w) = (at.x + 52., at.w - 64.);
        c.line_of(line(&cell.name, x, at.mid() - 8., w, TEXT, inks.loud));
        // Where it lies tells two of one name apart.
        let holder = cell.path.parent().unwrap_or(Path::new(""));
        c.line_of(Line {
            cut: Cut::Middle,
            ..line(
                &holder.to_string_lossy(),
                x,
                at.mid() + 9.,
                w,
                11.5,
                inks.quiet,
            )
        });
    }
    fn draw_disk(&self, c: &Canvas, s: &Skin, (i, k): (usize, usize), cell: &Cell, inks: Inks) {
        let shared = self.shared.borrow();
        let Some(d) = shared.drives.get(cell.of) else {
            return;
        };
        let at = cell.at;
        let ejecting = shared.ejecting.contains(&d.root);
        let words = words::room(d, ejecting, true);
        let used = used(d);
        let button = self.control(Spot::Out(i, k)).is_some();
        let right = at.right() - if button { 42. } else { 14. };
        // The ring stands where the icon of Windows would.
        let ours = !shared.choices.windows_icons;
        let ring = ours && s.is(InterfaceStyle::Sable) && c.theme().is_none();
        let (x, name, said) = if ring {
            (at.x + 62., at.mid() - 9., at.mid() + 10.)
        } else {
            (at.x + 44., at.y + 16., at.y + 34.)
        };
        match used.filter(|_| ring) {
            Some(used) => c.fade(inks.alpha, || {
                marks::gauge(c, s, Rect::new(at.x + 13., at.mid() - 18., 36., 36.), used)
            }),
            None => {
                let y = if ring { at.mid() } else { name + 2. };
                let x = at.x + if ring { 21. } else { 12. };
                if !self.draw_own(c, &d.root, (x, y - 10.), 20., inks.alpha) {
                    c.glyph_stamp(of_drive(d), x, y - 10., 20., inks.quiet)
                }
            }
        }
        c.line_of(line(&cell.name, x, name, right - x, TEXT, inks.loud));
        c.line_of(Line {
            weight: TABULAR,
            ..line(&words, x, said, right - x, 11.5, inks.quiet)
        });
        if let Some(used) = used.filter(|_| !ring) {
            let bar = Rect::new(x, at.y + 47., right - x, 8.);
            if c.theme().is_some() {
                // One ink on whatever the tile stands on.
                c.ring(bar.x, bar.y, bar.w, bar.h, 0., inks.loud, 1., 1.);
                c.fill(bar.x, bar.y, bar.w * used, bar.h, 0., inks.loud, 1.)
            } else {
                marks::gauge(c, s, bar, used)
            }
        }
        if button {
            self.draw_eject(c, s, Spot::Out(i, k), ejecting)
        }
    }
    fn draw_used(&self, c: &Canvas, s: &Skin, cell: &Cell, inks: Inks) {
        let shared = self.shared.borrow();
        let Some(used) = cell.used(&shared) else {
            return;
        };
        let (at, size) = (cell.at, self.row.icon());
        let (x, y) = (at.x + 8., at.mid());
        let top = y - size / 2.;
        if used.folder {
            if self.draw_any_folder(c, (x, top), size, inks.alpha) {
            } else if c.theme().is_some() {
                c.glyph_stamp(Glyph::Folder, x, top, size, inks.loud)
            } else {
                marks::folder(c, s, x, top, size, inks.alpha)
            }
        } else {
            let kind = shared.kinds.of(&ending(&used.path), self.icon_px());
            if let Some(icon) = kind.and_then(|k| k.icon.as_ref()) {
                marks::icon(c, icon, (x, top), size, inks.alpha)
            }
        }
        // The name, where it is, and when it was used, for as many as there is
        // room.
        let (from, end) = (x + size + 8., at.right() - 8.);
        let mut right = end;
        if at.w >= 360. && used.time > 0 {
            right -= 148.;
            let mut text = String::new();
            let m = Moment::of(used.time);
            words::moment(m, self.today, shared.day_first, shared.whole_day, &mut text);
            c.line_of(Line {
                weight: TABULAR,
                ..line(&text, right, y, 140., 12., inks.quiet)
            });
            right -= 16.
        }
        if at.w >= 560. {
            let middle = from + (right - from) * 0.5;
            let holder = cell.path.parent().unwrap_or(Path::new(""));
            c.line_of(Line {
                cut: Cut::Middle,
                ..line(
                    &holder.to_string_lossy(),
                    middle,
                    y,
                    right - middle,
                    12.,
                    inks.quiet,
                )
            });
            right = middle - 16.
        }
        c.line_of(Line {
            cut: Cut::Middle,
            ..line(&cell.name, from, y, right - from, TEXT, inks.loud)
        });
    }
    /// The button that takes a drive out. It rests while Windows is asked.
    pub(super) fn draw_eject(&self, c: &Canvas, s: &Skin, spot: Spot, asked: bool) {
        let Some(at) = self.control(spot).map(|c| c.at) else {
            return;
        };
        let hot = self.over == Some(spot) && !asked;
        if hot {
            self.draw_face(c, s, spot)
        }
        let ink = if hot { WHITE } else { s.quiet() };
        c.fade(if asked { 0.4 } else { 1. }, || {
            c.glyph_stamp(
                Glyph::Eject,
                at.x + (at.w - 14.) / 2.,
                at.mid() - 7.,
                14.,
                ink,
            )
        })
    }
}
/// How full a drive is, nought to one.
pub(super) fn used(d: &Drive) -> Option<f32> {
    let (free, all) = d.room.filter(|r| r.1 > 0)?;
    Some(1. - free as f32 / all as f32)
}
pub(super) fn of_drive(d: &Drive) -> Glyph {
    match d.kind {
        DriveKind::Network => Glyph::Network,
        _ => Glyph::Drive,
    }
}
