//! How a menu is drawn: one body that grows out of what was pressed, a plate
//! that travels with the pointer and the arrow keys, and the rows over it.
use super::*;
use crate::launcher::keycaps;
use render::{MenuInk as Ink, MENU_CARD as CARD, MENU_INSET as INSET, MENU_MARK as MARK};

/// The piece of the card a menu starts as, over what was pressed.
const SEED: (f32, f32) = (112., 40.);
impl Menu {
    /// The card as it stands this frame. It starts as a small piece over what
    /// was pressed and grows to its full size from there. On its way out it
    /// only turns back: by then it has faded.
    fn body(&self) -> (f32, f32, f32, f32, f32) {
        let (w, h) = (WIDTH, self.height() + self.rise.x);
        let (x, y) = (self.x, self.y - self.rise.x);
        let t = self.grow.x * (1. - 0.16 * (1. - self.reveal.x));
        let (sw, sh) = (SEED.0, SEED.1.min(h));
        let (fx, fy) = self.from.unwrap_or((x + w / 2., y + h));
        let left = (fx - sw / 2.).clamp(x, x + w - sw);
        let top = (fy - sh / 2.).clamp(y, y + h - sh);
        let at = |a: f32, b: f32| a * (1. - t) + b * t;
        (at(left, x), at(top, y), at(sw, w), at(sh, h), CARD)
    }
    /// The card's outline as drawn this frame, for the glass behind it.
    pub fn outline(&self) -> Outline {
        let (x, y, w, h, r) = self.body();
        Outline::Round { x, y, w, h, r }
    }
    pub fn draw(&self, c: &Canvas) {
        self.draw_accent(c, VIOLET)
    }
    pub fn draw_accent(&self, c: &Canvas, hue: u32) {
        let mut skin = reading(SKIN.get());
        // Over a surface's own words nothing of them may come through.
        if self.over {
            skin.alpha = skin.alpha.max(0.97)
        }
        let how = HOW.get();
        let body @ (x, y, w, h, _) = self.body();
        c.opacity(self.reveal.x);
        c.menu_card(body, skin);
        let _own = c.pale_scope(skin.light);
        // While the card's edge is still on its way, nothing is drawn past
        // it, and the rows are carried along by its near side.
        c.clip(x, y, w, h, || {
            c.local(x, self.y, 1., || self.pages(c, Ink { hue, skin, how }))
        });
        c.opacity(1.)
    }
    /// The rows of the page showing, and those of one on its way out.
    fn pages(&self, c: &Canvas, ink: Ink) {
        let (h, turn) = (self.height(), self.turn.x);
        if self.dock.is_none() {
            let quiet = ink.skin.secondary_ink();
            c.text(&self.title, 19., 18., WIDTH - 38., 11.5, 1, quiet)
        }
        // The last page leaves as the new one pushes it out. The two stand
        // on one lower edge and never lie over each other.
        let leaving = self.leaving();
        if turn < 1. && !leaving.is_empty() {
            c.fade(1. - turn, || {
                let low = h - self.height_of(leaving);
                c.local(-self.way * WIDTH * turn, low, 1., || {
                    for (i, item) in leaving.iter().enumerate() {
                        let mid = self.top_in(leaving, i) + Self::pitch(leaving) / 2.;
                        self.row(c, item, mid, None, ink)
                    }
                })
            })
        }
        c.local(self.way * WIDTH * (1. - turn), 0., 1., || {
            let t = self.grow.x;
            c.fade(((t - 0.4) * 2.).clamp(0., 1.), || self.plate(c, ink));
            // Rows arrive outward from what was pressed.
            let from = self.from.map_or(h, |f| f.1 - self.y);
            for (i, item) in self.rows.iter().enumerate() {
                let mid = self.top(i) + Self::pitch(&self.rows) / 2.;
                let far = ((mid - from) / h).clamp(-1., 1.);
                let a = if t >= 1. {
                    1.
                } else {
                    ((t - 0.2 - 0.35 * far.abs()) / 0.4).clamp(0., 1.)
                };
                c.fade(a, || {
                    c.local(0., -8. * far * (1. - a), 1., || {
                        self.row(c, item, mid, Some(i), ink)
                    })
                })
            }
        })
    }
    /// How near the plate is to row `i`: one when it stands under it.
    fn near(&self, i: usize) -> f32 {
        1. - ((self.highlight.x - self.top(i)).abs() / Self::pitch(&self.rows)).min(1.)
    }
    /// The plate under the chosen row. It is drawn out along the way it
    /// travels, so a long move reads as one piece gliding and not as rows
    /// lighting up.
    fn plate(&self, c: &Canvas, ink: Ink) {
        let (w, h) = (WIDTH - 2. * INSET, Self::pitch(&self.rows) - 2.);
        // Over a row that destroys something the plate turns rose.
        let near = (0..self.rows.len())
            .filter(|&i| self.rows[i].danger)
            .map(|i| self.near(i))
            .fold(0., f32::max);
        let still = ink.how.calm || ink.how.plays.is_none();
        let l = Lozenge {
            x: INSET,
            y: self.highlight.x + 1.,
            w,
            h,
            r: c.pill(h).min(concentric(CARD, INSET)),
            press: self.press.x,
            pull: (0., if still { 0. } else { self.highlight.v }),
        };
        c.menu_plate(l, near, self.flood.x, ink)
    }
    /// One row: its mark, its name, and what stands at its end. Marks share
    /// one column 18 wide and everything at the end shares one right edge.
    /// `at` is where it stands on the page showing.
    fn row(&self, c: &Canvas, item: &Item, mid: f32, at: Option<usize>, ink: Ink) {
        let Ink { skin, how, .. } = ink;
        let pitch = Self::pitch(&self.rows);
        if item.divider {
            c.menu_line(mid - pitch / 2. - 5., WIDTH)
        }
        let near = at.map_or(0., |i| self.near(i));
        // A row that asks for its second press turns to plain ink over rose.
        let asks = if item.twice && at.is_some() {
            self.flood.x
        } else {
            0.
        };
        let (color, mark) = if item.danger {
            let color = mix(rose(skin), WHITE, asks);
            (color, color)
        } else {
            (WHITE, mix(LIGHT, WHITE, near))
        };
        let y = mid - 9.;
        match item.action {
            WidgetLayout(layout) if layout != DockWidgetStyle::Dial => layout_mark(c, layout, mid),
            WidgetLayout(_) => c.glyph(Glyph::Clock, 19., y, 18., LIGHT),
            _ => match Moving::gesture_of(item.icon).filter(|_| at == Some(self.at)) {
                Some(m) if self.armed.is_some() => {
                    c.moving(m, how.change(m, self.since), (19., y), 18., mark, how)
                }
                Some(m) => c.moving(m, how.hover(m, self.since), (19., y), 18., mark, how),
                None => c.glyph(item.icon, 19., y, 18., mark),
            },
        }
        let (name, keys) = item.split();
        let mut right = WIDTH - 17.;
        match item.trail {
            Trail::More => {
                right -= 14.;
                // It leans the way the page will go.
                let x = right + 2. * near;
                c.glyph(Glyph::Right, x, mid - 8., 16., skin.secondary_ink())
            }
            Trail::Check(on) | Trail::Radio(on) => {
                right -= MARK + 1.;
                let t = at.map_or(if on { 1. } else { 0. }, |i| self.drawn(i));
                let place = (right, c.snap(mid - MARK / 2.));
                if matches!(item.trail, Trail::Check(_)) {
                    c.menu_check(t, place, ink)
                } else {
                    c.menu_radio(t, place, ink)
                }
            }
            Trail::None => {}
        }
        if matches!(item.action, Category(..)) {
            // The caps keep their column whether or not a mark follows.
            right = keycaps(c, WIDTH - 43., mid - 10., keys)
        } else if at == Some(0) && self.count > 0 {
            right = keycaps(c, right, mid - 10., &self.count.to_string())
        } else if !keys.is_empty() {
            right = keycaps(
                c,
                right - if right < WIDTH - 17. { 8. } else { 0. },
                mid - 10.,
                keys,
            )
        }
        let say = |text: &str, y: f32| c.text(text, 48., y - 0.5, right - 56., 13., 1, color);
        if asks <= 0. {
            say(name, mid)
        } else {
            // The question comes up where the name stood.
            c.fade(1. - 2. * asks, || say(name, mid - 9. * asks));
            c.fade(2. * asks - 1., || say(ARMED, mid + 9. * (1. - asks)))
        }
    }
    /// How far the mark of row `i` is drawn. One that is on draws itself as
    /// the menu opens. A press changes it before the menu goes.
    fn drawn(&self, i: usize) -> f32 {
        let on = |i: usize| f32::from(self.rows[i].checked());
        let radio = |i: usize| matches!(self.rows[i].trail, Trail::Radio(_));
        match self.chosen {
            Some(k) if k == i && radio(i) => on(i).max(self.flip.x),
            Some(k) if k == i => on(i) + (1. - 2. * on(i)) * self.flip.x,
            Some(k) if radio(k) && radio(i) => on(i) * (1. - self.flip.x),
            Some(_) => on(i),
            None => on(i) * ((self.grow.x - 0.45) / 0.55).clamp(0., 1.),
        }
    }
}
/// A small plan of how the clock and weather stand on the Dock.
fn layout_mark(c: &Canvas, layout: DockWidgetStyle, mid: f32) {
    let h = if layout == DockWidgetStyle::Compact {
        7.
    } else {
        13.
    };
    let top = mid - h * 0.5;
    if layout == DockWidgetStyle::Separate {
        for x in [19., 29.] {
            c.fill(x, top, 8., h, 2.5, LIGHT, 0.15);
            c.ring(x, top, 8., h, 2.5, LIGHT, 1., 1.45)
        }
    } else {
        c.fill(19., top, 18., h, 3., LIGHT, 0.15);
        c.ring(19., top, 18., h, 3., LIGHT, 1., 1.45);
        c.line(28., top + 2.5, 28., top + h - 2.5, 1.3, LIGHT, 1.)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use render::Preferences;
    #[test]
    fn a_menu_grows_out_of_what_was_pressed() {
        let prefs = Preferences::default();
        for from in [
            None,
            Some((40., 380.)),
            Some((170., 20.)),
            Some((900., -90.)),
        ] {
            let mut m = Menu::new(surface_items(&prefs), Some(0), 0);
            (m.x, m.y, m.from) = (20., 20., from);
            let (first, last) = (m.body(), m.height());
            assert_eq!((first.2, first.3), SEED);
            let mut wide = first.2;
            while m.update(1. / 60., false) {
                let (x, y, w, h, _) = m.body();
                // The window keeps this much clear for it to settle in.
                assert!(x > 20. - PAD && x + w < 20. + WIDTH + PAD);
                assert!(y > 20. - PAD && y + h < 20. + last + PAD);
                assert!(w >= wide || w > WIDTH - 4.);
                wide = w
            }
            assert_eq!(m.body(), (20., 20., WIDTH, last, CARD));
        }
    }
    #[test]
    fn a_mark_changes_before_the_menu_goes() {
        let prefs = Preferences {
            show_clock: true,
            ..Default::default()
        };
        let mut m = Menu::new(utility_items(&prefs), Some(0), 0);
        m.update(1., true);
        let at = |action| m.rows.iter().position(|r| r.action == action).unwrap();
        let (was, now) = (
            at(WidgetLayout(prefs.dock_widget_style)),
            at(WidgetLayout(DockWidgetStyle::Dial)),
        );
        assert_eq!((m.drawn(was), m.drawn(now)), (1., 0.));
        assert!(!m.arm(now, 0.));
        while m.reveal.x == 1. {
            assert!(m.leave(1. / 60., false))
        }
        assert_eq!((m.drawn(was), m.drawn(now)), (0., 1.));
        // One that is let go of without a choice leaves at once.
        let mut m = Menu::new(utility_items(&prefs), Some(0), 0);
        m.update(1., true);
        m.leave(1. / 60., false);
        assert!(m.reveal.x < 1.)
    }
}
