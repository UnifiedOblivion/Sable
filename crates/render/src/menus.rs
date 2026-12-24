//! What every menu of Sable is made of: its card, the plate under the chosen
//! row, the marks that say whether something is on, and the caps of keys. The
//! Dock's and the Notch's menus and those of Files draw with these.
use super::*;
use accent::contrast;

/// The radius of a menu's card, and how far inside it the plate stands.
pub const MENU_CARD: f32 = 18.;
pub const MENU_INSET: f32 = 7.;
/// A check box or a radio mark, at the end of its row.
pub const MENU_MARK: f32 = 16.;
/// What everything on one menu is drawn with.
#[derive(Clone, Copy, Debug)]
pub struct MenuInk {
    pub hue: u32,
    pub skin: Palette,
    pub how: Manner,
}
/// Tint of an action that closes, quits or destroys: pale on a dark card and
/// deep on a pale one, so its name reads on both.
pub fn rose(skin: Palette) -> u32 {
    if skin.light {
        0x9c1730
    } else {
        0xf08a94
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

impl Canvas<'_> {
    /// The body of a menu, with the light that falls on its upper edge. It
    /// comes first in a frame.
    pub fn menu_card(&self, body: (f32, f32, f32, f32, f32), skin: Palette) {
        self.ground((body, skin), |c, ((x, y, w, h, r), skin)| {
            c.panel(x, y, w, h, r, skin);
            let _own = c.pale_scope(skin.light);
            let light = [(0., WHITE, 0.05), (1., WHITE, 0.)];
            let k = if skin.focus { 0.25 } else { 1. };
            c.radial(x, y, w, h, r, (x + w / 2., y), (w * 0.7, 120.), &light, k)
        })
    }
    /// The plate under the chosen row. `danger` is how near it is to one that
    /// destroys something: there it turns rose, and fills from the mark on as
    /// `flood` rises, once that row waits for a second press.
    pub fn menu_plate(&self, l: Lozenge, danger: f32, flood: f32, ink: MenuInk) {
        let MenuInk { hue, skin, how } = ink;
        let Lozenge { x, y, w, h, r, .. } = l;
        self.fade(1. - danger, || {
            if self.theme().is_some() {
                return self.selection(x, y, w, h, r, hue, skin);
            }
            self.lozenge(l, hue, skin)
        });
        if danger <= 0. {
            return;
        }
        let ink = rose(skin);
        self.fill(x, y, w, h, r, ink, (0.15 + 0.06 * l.press) * danger);
        if flood > 0. {
            let mut reach = w * flood;
            if how.world == World::Cells {
                reach = (reach / 4.).floor() * 4.
            }
            self.clip(x, y, reach, h, || {
                self.fill(x, y, w, h, r, ink, 0.24 * danger)
            })
        }
        let edge = if skin.contrast {
            0.9
        } else {
            0.32 + 0.58 * flood
        };
        self.ring(x, y, w, h, r, ink, edge * danger, self.px)
    }
    /// The line above a group of rows, on a card `w` wide.
    pub fn menu_line(&self, y: f32, w: f32) {
        let line = [(0., WHITE, 0.03), (0.5, WHITE, 0.17), (1., WHITE, 0.03)];
        self.linear(16., self.snap(y), w - 32., self.px, 0., true, &line)
    }
    /// A check box, from hollow at nought to filled with its check at one.
    pub fn menu_check(&self, t: f32, (x, y): (f32, f32), ink: MenuInk) {
        let MenuInk { hue, skin, how } = ink;
        const MARK: f32 = MENU_MARK;
        let r = self.pill(MARK).min(5.);
        let half = self.px / 2.;
        let edge = if skin.contrast { 0.9 } else { 0.5 };
        let inner = MARK - self.px;
        if t < 1. || skin.contrast {
            let (x, y) = (x + half, y + half);
            self.ring(x, y, inner, inner, r - half, WHITE, edge, self.px)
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
                    self.fill(x + i as f32 * 2., y + j as f32 * 2., 2., 2., 0., ink, 1.)
                }
                return;
            }
            // The short leg takes a third of the time and the long one the
            // rest.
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
            self.stroke(x + from.0, y + from.1, &path[..legs], ink, 1., 1.7)
        };
        if skin.contrast {
            return self.fade(full, || draw(WHITE));
        }
        self.inked(false, || {
            self.fade(full, || {
                self.fill(x, y, MARK, MARK, r, hue, 1.);
                if skin.glass_lens > 0. {
                    let top = [(0., WHITE, 0.3), (0.55, WHITE, 0.)];
                    self.linear(x, y, MARK, MARK, r, false, &top)
                }
            });
            if line > 0. {
                draw(over_accent(hue))
            }
        })
    }
    /// A radio mark, from an empty ring at nought to one with its dot at one.
    pub fn menu_radio(&self, t: f32, (x, y): (f32, f32), ink: MenuInk) {
        let MenuInk { hue, skin, how } = ink;
        const MARK: f32 = MENU_MARK;
        let (mx, my, r) = (x + MARK / 2., y + MARK / 2., (MARK - self.px) / 2.);
        let edge = if skin.contrast { 0.9 } else { 0.5 };
        let lit = if skin.contrast { WHITE } else { hue };
        self.fade(1. - t, || self.circle(mx, my, r, r, WHITE, edge, self.px));
        if t <= 0. {
            return;
        }
        self.fade(t, || {
            self.circle(mx, my, r - 0.25, r - 0.25, lit, 1., 1.5)
        });
        if how.world == World::Cells {
            // A dot of cells: the middle four, then the arms around them.
            for (n, (i, j, w, h)) in [(3, 3, 2, 2), (3, 2, 2, 4), (2, 3, 4, 2)]
                .into_iter()
                .enumerate()
            {
                if t * 3. > n as f32 {
                    let at = |v: i32| v as f32 * 2.;
                    self.fill(x + at(i), y + at(j), at(w), at(h), 0., lit, 1.)
                }
            }
        } else {
            self.dot(mx, my, 4. * t, lit, 1.)
        }
    }
    /// A shortcut as one cap for each key, ending at `right`. Keys are parted
    /// by a space or a plus. Enter is its mark. `down` is how far each is
    /// pressed. Returns where the first cap starts.
    pub fn keycaps(&self, right: f32, y: f32, keys: &str, down: impl Fn(&str) -> f32) -> f32 {
        const INK: u32 = 0xdbdae6;
        let mut x = right;
        for name in keys.rsplit([' ', '+']).filter(|k| !k.is_empty()) {
            if x < right {
                x -= 3.
            }
            let down = down(name);
            let (y, ink) = (y + down, mix(INK, WHITE, down));
            if name == "Enter" {
                x -= 22.;
                self.keycap(x, y, 22., 20., down);
                self.glyph(Glyph::Return, x + 4.5, y + 3.5, 13., ink)
            } else {
                let w = (self.measure(name, 11., 1) + 11.).round().max(20.);
                x -= w;
                self.keycap(x, y, w, 20., down);
                self.text_center(name, x, y + 9.5, w, 11., 1, ink)
            }
        }
        x
    }
}
