//! The places at the side: the pinned folders and the drives.
use super::{line, marks, Skin};
use crate::{layout::TEXT, words, Files, Rect, Spot};
use platform_win::listing::{DriveKind, Home};
use render::{mix, Canvas, Glyph, InterfaceStyle, Line, TABULAR, WHITE};

fn glyph(home: Home) -> Glyph {
    match home {
        Home::Desktop => Glyph::Display,
        Home::Downloads => Glyph::Download,
        Home::Documents => Glyph::File,
        Home::Pictures => Glyph::Image,
        Home::Music => Glyph::Music,
        Home::Videos => Glyph::Film,
        Home::Profile => Glyph::Folder,
    }
}
impl Files {
    pub(super) fn draw_side(&self, c: &Canvas, s: &Skin) {
        let shared = self.shared.borrow();
        let here = self.pane().shown_path(self.now);
        let folded = self.is_folded();
        if !folded {
            for (spot, name) in [
                (Spot::Pin(0), words::PINNED),
                (Spot::Drive(0), words::DRIVES),
            ] {
                if let Some(first) = self.control(spot) {
                    let y = first.at.y - 13.;
                    c.line_of(line(name, first.at.x + 8., y, 160., 11.5, s.faint()));
                }
            }
        }
        // The place one is in, or the nearest above it.
        let within = |p: &std::path::Path| here.starts_with(p);
        let best = shared
            .pins
            .iter()
            .filter(|p| within(&p.path))
            .max_by_key(|p| p.path.as_os_str().len())
            .map(|p| &p.path);
        for (i, pin) in shared.pins.iter().enumerate() {
            let Some(at) = self.control(Spot::Pin(i)).map(|c| c.at) else {
                continue;
            };
            let on = best == Some(&pin.path);
            let ink = self.draw_place(c, s, Spot::Pin(i), at, on);
            c.glyph_stamp(glyph(pin.home), at.x + 8., at.mid() - 8., 16., ink.1);
            if !folded {
                let name = words::home(pin.home);
                c.line_of(line(name, at.x + 32., at.mid(), at.w - 40., TEXT, ink.0));
            }
        }
        for (i, d) in shared.drives.iter().enumerate() {
            let Some(at) = self.control(Spot::Drive(i)).map(|c| c.at) else {
                continue;
            };
            let on = best.is_none() && within(&d.root);
            let ink = self.draw_place(c, s, Spot::Drive(i), at, on);
            self.draw_drive(c, s, d, at, ink, folded)
        }
    }
    /// What a place stands on, and the ink for its name and its mark.
    fn draw_place(&self, c: &Canvas, s: &Skin, spot: Spot, at: Rect, on: bool) -> (u32, u32) {
        if on {
            if let Some(t) = c.theme() {
                c.inked(false, || {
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
                })
            } else if s.is(InterfaceStyle::Dither) {
                // A mark of the same print the rows have.
                let y = c.snap(at.y + 6.);
                c.fill(c.snap(at.x), y, 2. * c.px, at.h - 12., 0., s.hue, 1.);
                marks::face(c, s, at, 0.055)
            } else {
                marks::face(
                    c,
                    s,
                    at,
                    if s.is(InterfaceStyle::Focus) {
                        0.065
                    } else {
                        0.08
                    },
                )
            }
        }
        self.draw_face(c, s, spot);
        if on || self.over == Some(spot) {
            return (WHITE, WHITE);
        }
        (mix(s.quiet(), WHITE, 0.35), s.quiet())
    }
    fn draw_drive(
        &self,
        c: &Canvas,
        s: &Skin,
        d: &platform_win::listing::Drive,
        at: Rect,
        (ink, mark): (u32, u32),
        folded: bool,
    ) {
        let used = d
            .room
            .map(|(free, all)| 1. - free as f32 / all.max(1) as f32);
        let ring = s.is(InterfaceStyle::Sable) && c.theme().is_none();
        let mid = if folded { at.mid() } else { at.y + 13. };
        match used.filter(|_| ring) {
            Some(used) => {
                let mid = at.mid();
                marks::gauge(c, s, Rect::new(at.x + 6., mid - 10., 20., 20.), used)
            }
            None => {
                let g = match d.kind {
                    DriveKind::Network => Glyph::Network,
                    _ => Glyph::Drive,
                };
                let y = if folded || ring { at.mid() } else { mid };
                c.glyph_stamp(g, at.x + 8., y - 8., 16., mark)
            }
        }
        if folded {
            return;
        }
        let (x, w) = (at.x + 32., at.w - 40.);
        let name = words::drive(&d.label, d.letter);
        c.line_of(line(&name, x, mid, w, TEXT, ink));
        let low = at.y + 28.;
        let Some((free, _)) = d.room else {
            // It has not answered yet, and may never.
            c.line_of(line(words::NO_ANSWER, x, low, w, 11., s.faint()));
            return;
        };
        let free = words::free(free);
        let wide = c.renderer().line_width(&free, 11., TABULAR);
        let text = Line {
            weight: TABULAR,
            ..line(&free, x, low, w, 11., s.faint())
        };
        if ring || c.theme().is_some() {
            c.line_of(text);
            return;
        }
        c.line_of(Line {
            right: true,
            ..text
        });
        let bar = Rect::new(x, low - 4., w - wide - 10., 8.);
        marks::gauge(c, s, bar, used.unwrap_or(0.))
    }
}
