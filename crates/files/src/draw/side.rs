//! The places at the side: the pinned folders and the drives.
use super::{line, marks, page, Skin};
use crate::{
    layout::{HEAD, TEXT},
    words, Files, Rect, Spot,
};
use platform_win::listing::Place;
use render::{mix, Canvas, InterfaceStyle, Line, TABULAR, WHITE};

impl Files {
    pub(super) fn draw_side(&self, c: &Canvas, s: &Skin) {
        let shared = self.shared.borrow();
        let here = self.pane().shown_path(self.now);
        let folded = self.is_folded();
        // Those without room are scrolled out of sight.
        let seen = |spot| self.control(spot).map(|c| c.at).filter(|at| at.h > 0.);
        let top = self.layout.side.y;
        if !folded {
            for (spot, name) in [
                (Spot::Pin(0), words::PINNED),
                (Spot::Place(0), words::PLACES),
                (Spot::Drive(0), words::DRIVES),
            ] {
                if let Some(first) = seen(spot).filter(|at| at.y - HEAD >= top - 0.5) {
                    let y = first.y - 13.;
                    c.line_of(line(name, first.x + 8., y, 160., 11.5, s.faint()));
                }
            }
        }
        if let Some(t) = self.layout.side_thumb {
            c.fill(t.right() - 3., t.y, 3., t.h, 1.5, WHITE, 0.2)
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
            let Some(at) = seen(Spot::Pin(i)) else {
                continue;
            };
            let on = best == Some(&pin.path);
            let ink = self.draw_place(c, s, Spot::Pin(i), at, on);
            let (mark, to) = (marks::of_home(pin.home), (at.x + 8., at.mid() - 8.));
            if !self.draw_own(c, &pin.path, to, 16., 1.) {
                c.glyph_stamp(mark, to.0, to.1, 16., ink.1)
            }
            if !folded {
                let name = shared.name_of(&pin.path);
                c.line_of(line(&name, at.x + 32., at.mid(), at.w - 40., TEXT, ink.0));
            }
        }
        for (i, place) in Place::ALL.into_iter().enumerate() {
            let Some(at) = seen(Spot::Place(i)) else {
                continue;
            };
            let on = Place::of(here) == Some(place);
            let ink = self.draw_place(c, s, Spot::Place(i), at, on);
            let (mark, to) = (marks::of_place(place), (at.x + 8., at.mid() - 8.));
            if !self.draw_own(c, &place.path(), to, 16., 1.) {
                c.glyph_stamp(mark, to.0, to.1, 16., ink.1)
            }
            if !folded {
                let name = shared.place(place);
                c.line_of(line(name, at.x + 32., at.mid(), at.w - 40., TEXT, ink.0));
            }
        }
        for (i, d) in shared.drives.iter().enumerate() {
            let Some(at) = seen(Spot::Drive(i)) else {
                continue;
            };
            let on = best.is_none() && within(&d.root);
            let ink = self.draw_place(c, s, Spot::Drive(i), at, on);
            let ejecting = shared.ejecting.contains(&d.root);
            let button = self.control(Spot::Eject(i)).is_some();
            let room = Rect {
                w: at.w - if button { 28. } else { 0. },
                ..at
            };
            self.draw_drive(c, s, (d, ejecting), room, ink, folded);
            if button {
                self.draw_eject(c, s, Spot::Eject(i), ejecting)
            }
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
        (d, ejecting): (&platform_win::listing::Drive, bool),
        at: Rect,
        (ink, mark): (u32, u32),
        folded: bool,
    ) {
        let used = page::used(d);
        // The ring stands where the icon of Windows would.
        let ours = !self.choices().windows_icons;
        let ring = ours && s.is(InterfaceStyle::Sable) && c.theme().is_none();
        let mid = if folded { at.mid() } else { at.y + 13. };
        match used.filter(|_| ring) {
            Some(used) => {
                let mid = at.mid();
                marks::gauge(c, s, Rect::new(at.x + 6., mid - 10., 20., 20.), used)
            }
            None => {
                let y = if folded || ring { at.mid() } else { mid };
                if !self.draw_own(c, &d.root, (at.x + 8., y - 8.), 16., 1.) {
                    c.glyph_stamp(page::of_drive(d), at.x + 8., y - 8., 16., mark)
                }
            }
        }
        if folded {
            return;
        }
        let (x, w) = (at.x + 32., at.w - 40.);
        let name = words::drive(&d.label, d.letter);
        c.line_of(line(&name, x, mid, w, TEXT, ink));
        let low = at.y + 28.;
        let free = words::room(d, ejecting, false);
        let wide = c.renderer().line_width(&free, 11., TABULAR);
        let text = Line {
            weight: TABULAR,
            ..line(&free, x, low, w, 11., s.faint())
        };
        // A bar too short to say anything is left out.
        let none = used.is_none() || ejecting || w - wide < 34.;
        if ring || c.theme().is_some() || none {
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
