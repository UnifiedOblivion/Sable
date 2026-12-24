//! How a menu is drawn: one body that grows out of what was pressed, a plate
//! that travels with the pointer and the arrow keys, and the rows over it.
use super::*;
use crate::launcher::keycaps;
use platform_win::accent::contrast;
use render::Path;

/// The card's radius, and how far inside it the plate stands.
const CARD: f32 = 18.;
const INSET: f32 = 7.;
/// The piece of the card a menu starts as, over what was pressed.
const SEED: (f32, f32) = (112., 40.);
/// A check box or a radio mark, at the end of its row.
const MARK: f32 = 16.;
/// What everything on one menu is drawn with.
#[derive(Clone, Copy)]
struct Ink {
    hue: u32,
    skin: Palette,
    how: Manner,
}
/// Tint of an action that closes or quits: pale on a dark card and deep on
/// a pale one, so its name reads on both.
fn rose(skin: Palette) -> u32 {
    if skin.light {
        0x9c1730
    } else {
        0xf08a94
    }
}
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
        c.ground((body, skin), |c, ((x, y, w, h, r), skin)| {
            c.panel(x, y, w, h, r, skin);
            let _own = c.pale_scope(skin.light);
            let light = [(0., WHITE, 0.05), (1., WHITE, 0.)];
            let k = if skin.focus { 0.25 } else { 1. };
            c.radial(x, y, w, h, r, (x + w / 2., y), (w * 0.7, 120.), &light, k)
        });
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
    fn plate(&self, c: &Canvas, Ink { hue, skin, how }: Ink) {
        let (w, h) = (WIDTH - 2. * INSET, Self::pitch(&self.rows) - 2.);
        let (x, y) = (INSET, self.highlight.x + 1.);
        let r = c.pill(h).min(concentric(CARD, INSET));
        // Over a row that destroys something the plate turns rose.
        let near = (0..self.rows.len())
            .filter(|&i| self.rows[i].danger)
            .map(|i| self.near(i))
            .fold(0., f32::max);
        c.fade(1. - near, || {
            if c.theme().is_some() {
                return c.selection(x, y, w, h, r, hue, skin);
            }
            let still = how.calm || how.plays.is_none();
            let l = Lozenge {
                x,
                y,
                w,
                h,
                r,
                press: self.press.x,
                pull: (0., if still { 0. } else { self.highlight.v }),
            };
            c.lozenge(l, hue, skin)
        });
        if near <= 0. {
            return;
        }
        // It fills from the mark on, once the row waits for a second press.
        let (ink, t) = (rose(skin), self.flood.x);
        c.fill(x, y, w, h, r, ink, (0.15 + 0.06 * self.press.x) * near);
        if t > 0. {
            let mut reach = w * t;
            if how.world == World::Cells {
                reach = (reach / 4.).floor() * 4.
            }
            c.clip(x, y, reach, h, || c.fill(x, y, w, h, r, ink, 0.24 * near))
        }
        let edge = if skin.contrast { 0.9 } else { 0.32 + 0.58 * t };
        c.ring(x, y, w, h, r, ink, edge * near, c.px)
    }
    /// One row: its mark, its name, and what stands at its end. Marks share
    /// one column 18 wide and everything at the end shares one right edge.
    /// `at` is where it stands on the page showing.
    fn row(&self, c: &Canvas, item: &Item, mid: f32, at: Option<usize>, ink: Ink) {
        let Ink { skin, how, .. } = ink;
        let pitch = Self::pitch(&self.rows);
        if item.divider {
            let line = [(0., WHITE, 0.03), (0.5, WHITE, 0.17), (1., WHITE, 0.03)];
            let y = c.snap(mid - pitch / 2. - 5.);
            c.linear(16., y, WIDTH - 32., c.px, 0., true, &line)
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
                    check(c, t, place, ink)
                } else {
                    radio(c, t, place, ink)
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
/// Ink that reads on a fill of the accent.
fn over_accent(hue: u32) -> u32 {
    if contrast(WHITE, hue) >= 3. {
        WHITE
    } else {
        INK
    }
}
/// Cells of a check on a box eight cells wide, in the order it is drawn.
const TICK: [(u8, u8); 6] = [(1, 3), (2, 4), (3, 5), (4, 4), (5, 3), (6, 2)];
/// A check box, from hollow at nought to filled with its check at one.
fn check(c: &Canvas, t: f32, (x, y): (f32, f32), Ink { hue, skin, how }: Ink) {
    let r = c.pill(MARK).min(5.);
    let half = c.px / 2.;
    let edge = if skin.contrast { 0.9 } else { 0.5 };
    let inner = MARK - c.px;
    if t < 1. || skin.contrast {
        c.ring(
            x + half,
            y + half,
            inner,
            inner,
            r - half,
            WHITE,
            edge,
            c.px,
        )
    }
    if t <= 0. {
        return;
    }
    // The box fills first and the check is drawn over it.
    let full = (t * 2.5).min(1.);
    let line = ((t - 0.2) / 0.8).clamp(0., 1.);
    let draw = |ink: u32| {
        if how.world == World::Cells {
            let lit = (line * TICK.len() as f32).ceil() as usize;
            for &(i, j) in &TICK[..lit] {
                c.fill(x + i as f32 * 2., y + j as f32 * 2., 2., 2., 0., ink, 1.)
            }
            return;
        }
        // The short leg takes a third of the time and the long one the rest.
        let (from, turn, to) = ((4.3, 8.3), (7., 11.), (11.8, 5.6));
        let along = |a: (f32, f32), b: (f32, f32), t: f32| {
            let at = |a: f32, b: f32| a + (b - a) * t.clamp(0., 1.);
            Path::Line(x + at(a.0, b.0), y + at(a.1, b.1))
        };
        let path = [
            along(from, turn, line * 3.),
            along(turn, to, line * 1.5 - 0.5),
        ];
        let legs = if line > 1. / 3. { 2 } else { 1 };
        c.stroke(x + from.0, y + from.1, &path[..legs], ink, 1., 1.7)
    };
    if skin.contrast {
        return c.fade(full, || draw(WHITE));
    }
    c.inked(false, || {
        c.fade(full, || {
            c.fill(x, y, MARK, MARK, r, hue, 1.);
            if skin.glass_lens > 0. {
                let top = [(0., WHITE, 0.3), (0.55, WHITE, 0.)];
                c.linear(x, y, MARK, MARK, r, false, &top)
            }
        });
        if line > 0. {
            draw(over_accent(hue))
        }
    })
}
/// A radio mark, from an empty ring at nought to one with its dot at one.
fn radio(c: &Canvas, t: f32, (x, y): (f32, f32), Ink { hue, skin, how }: Ink) {
    let (mx, my, r) = (x + MARK / 2., y + MARK / 2., (MARK - c.px) / 2.);
    let edge = if skin.contrast { 0.9 } else { 0.5 };
    let lit = if skin.contrast { WHITE } else { hue };
    c.fade(1. - t, || c.circle(mx, my, r, r, WHITE, edge, c.px));
    if t <= 0. {
        return;
    }
    c.fade(t, || c.circle(mx, my, r - 0.25, r - 0.25, lit, 1., 1.5));
    if how.world == World::Cells {
        // A dot of cells: the middle four, then the arms around them.
        for (n, (i, j, w, h)) in [(3, 3, 2, 2), (3, 2, 2, 4), (2, 3, 4, 2)]
            .into_iter()
            .enumerate()
        {
            if t * 3. > n as f32 {
                let at = |v: i32| v as f32 * 2.;
                c.fill(x + at(i), y + at(j), at(w), at(h), 0., lit, 1.)
            }
        }
    } else {
        c.dot(mx, my, 4. * t, lit, 1.)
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
