//! How the menu is drawn: with the card, the plate and the marks of the
//! menus of the Dock and the Notch, on the same measures. It stands there
//! whole in its first picture. Only the plate travels.
use super::*;
use render::{
    concentric, mix, reading, rose, Canvas, ContrastTheme, Cut, IconMotion, Line, Look, Lozenge,
    Manner, MenuInk, Moving, Outline, Palette, Preferences, SurfaceId, LIGHT, MENU_CARD,
    MENU_INSET, MENU_MARK, WHITE,
};

/// Where the names begin, and the least room at the right.
const NAME: f32 = 48.;
const END: f32 = 17.;
const TEXT: f32 = 13.;
const QUIET: f32 = 11.5;

/// What a menu is drawn with: the look the user gave to what pops up.
#[derive(Clone, Copy, Debug)]
pub struct MenuSkin {
    pub skin: Palette,
    pub hue: u32,
    pub how: Manner,
}
impl MenuSkin {
    /// `backed` says that the desktop is blurred behind the card, and `still`
    /// that nothing may move.
    pub fn of(
        look: Look,
        backed: bool,
        prefs: &Preferences,
        theme: Option<ContrastTheme>,
        still: bool,
    ) -> Self {
        let live = prefs.accent.ramp().live;
        let mut skin = Palette::for_preferences(look, backed, prefs, live);
        let hue = match theme {
            Some(theme) => {
                skin = skin.themed(theme);
                theme.highlight
            }
            None => {
                skin = skin.lifted();
                if skin.light {
                    prefs.accent_on(SurfaceId::Popups)
                } else {
                    live
                }
            }
        };
        Self {
            how: Manner::new(&skin, prefs, still),
            skin,
            hue,
        }
    }
}
impl Menu {
    /// The card's outline for the glass behind it, with its corner at `x, y`.
    pub fn outline(&self, x: f32, y: f32) -> Outline {
        Outline::Round {
            x,
            y,
            w: WIDTH,
            h: self.height(),
            r: MENU_CARD,
        }
    }
    /// Draw it with its corner at the canvas's own.
    pub fn draw(&self, c: &Canvas, s: &MenuSkin) {
        let skin = reading(s.skin);
        let ink = MenuInk {
            hue: s.hue,
            skin,
            how: s.how,
        };
        let h = self.height();
        c.menu_card((0., 0., WIDTH, h, MENU_CARD), skin);
        let _own = c.pale_scope(skin.light);
        let head = self.head();
        if head > 0. {
            self.draw_typed(c, skin)
        }
        let edge = EDGE / 2.;
        c.clip(0., head + edge, WIDTH, h - head - 2. * edge, || {
            c.local(0., -self.scroll, 1., || {
                self.draw_plate(c, ink);
                for (i, row) in self.rows.iter().enumerate() {
                    let at = self.row_at(i);
                    if at.foot() > 0. && at.y < h {
                        self.draw_row(c, row, i, ink)
                    }
                }
            })
        });
        let most = self.most();
        if most > 0. {
            let room = h - head - 2. * MENU_CARD;
            let high = (room * h / (h + most)).max(24.);
            let y = head + MENU_CARD + (room - high) * self.scroll / most;
            c.fill(WIDTH - 5., y, 2.5, high, 1.25, WHITE, 0.3)
        }
    }
    /// What was typed, with the caret behind it.
    fn draw_typed(&self, c: &Canvas, skin: Palette) {
        let mid = EDGE + PITCH / 2.;
        c.glyph(Glyph::Search, 19., mid - 9., 18., skin.secondary_ink());
        let room = WIDTH - NAME - END;
        // Its end is what is being written, so that stays in view.
        let wide = c.renderer().line_width(&self.typed, TEXT, 1);
        let x = NAME - (wide - room).max(0.);
        c.clip(NAME - 1., 0., room + 3., EDGE + PITCH, || {
            c.line_of(line(&self.typed, x, mid - 0.5, 8000., TEXT, WHITE));
            let at = c.snap(x + wide + 1.);
            c.fill(at, mid - 9., c.px.max(1.), 18., 0., WHITE, 0.95)
        });
        c.menu_line(EDGE + PITCH, WIDTH)
    }
    /// How near the plate is to a row: one when it stands under it.
    fn near(&self, i: usize) -> f32 {
        if self.at.is_none() {
            return 0.;
        }
        1. - ((self.highlight.x - self.top(i)).abs() / PITCH).min(1.)
    }
    fn draw_plate(&self, c: &Canvas, ink: MenuInk) {
        if self.at.is_none() {
            return;
        }
        let danger = (0..self.rows.len())
            .filter(|i| self.rows[*i].danger)
            .map(|i| self.near(i))
            .fold(0., f32::max);
        let still = ink.how.calm || ink.how.plays.is_none();
        let h = PITCH - 2.;
        let l = Lozenge {
            x: MENU_INSET,
            y: self.highlight.x + 1.,
            w: WIDTH - 2. * MENU_INSET,
            h,
            r: c.pill(h).min(concentric(MENU_CARD, MENU_INSET)),
            press: self.press.x,
            pull: (0., if still { 0. } else { self.highlight.v }),
        };
        c.menu_plate(l, danger, self.flood.x, ink)
    }
    fn draw_row(&self, c: &Canvas, row: &Row, i: usize, ink: MenuInk) {
        let MenuInk { skin, how, .. } = ink;
        let top = self.top(i);
        let mid = top + PITCH / 2.;
        if row.group && i > 0 {
            c.menu_line(top - 5., WIDTH)
        }
        if row.stand == Stand::Kept {
            return self.draw_kept(c, i, mid, skin);
        }
        let near = self.near(i);
        let quiet = skin.secondary_ink();
        // A row that asks for its second press turns to plain ink over rose.
        let asks = if row.twice { self.flood.x * near } else { 0. };
        let (color, mark) = match row.stand {
            _ if row.danger => {
                let color = mix(rose(skin), WHITE, asks);
                (color, color)
            }
            Stand::Ready => (WHITE, mix(LIGHT, WHITE, near)),
            _ => (quiet, quiet),
        };
        let there = match row.stand {
            Stand::Off => 0.5,
            // A theme has one ink, so one that is not ready yet is fainter.
            Stand::Soon if c.theme().is_some() => 0.7,
            _ => 1.,
        };
        c.fade(there, || {
            match &row.mark {
                Mark::None => {}
                Mark::Glyph(g) => match Moving::gesture_of(*g).filter(|_| self.at == Some(i)) {
                    Some(m) => {
                        let t = if self.is_armed(i) {
                            how.change(m, self.shown)
                        } else {
                            how.hover(m, self.shown)
                        };
                        c.moving(m, t, (19., mid - 9.), 18., mark, how)
                    }
                    None => c.glyph(*g, 19., mid - 9., 18., mark),
                },
                Mark::Image(image) => {
                    let (x, y) = (c.snap(20.), c.snap(mid - 8.));
                    let soon = if row.stand == Stand::Soon { 0.7 } else { 1. };
                    c.fade(soon, || c.image(image, x, y, 16., 16.))
                }
            }
            let right = self.draw_end(c, row, mid, near, ink);
            let room = right - NAME - 8.;
            let say = |text: &str, y: f32| {
                c.line_of(line(text, NAME, y - 0.5, room, TEXT, color));
            };
            if asks <= 0. {
                say(&row.name, mid)
            } else {
                // The question comes up where the name stood.
                c.fade(1. - 2. * asks, || say(&row.name, mid - 9. * asks));
                c.fade(2. * asks - 1., || say(words::ARMED, mid + 9. * (1. - asks)))
            }
        })
    }
    /// What stands at the end of a row, and where that begins.
    fn draw_end(&self, c: &Canvas, row: &Row, mid: f32, near: f32, ink: MenuInk) -> f32 {
        let quiet = ink.skin.secondary_ink();
        let mut right = WIDTH - END;
        match row.trail {
            Trail::None => {}
            Trail::More => {
                right -= 14.;
                // It leans the way the page will go.
                c.glyph(Glyph::Right, right + 2. * near, mid - 8., 16., quiet)
            }
            Trail::Check(on) | Trail::Radio(on) => {
                right -= MENU_MARK + 1.;
                let place = (right, c.snap(mid - MENU_MARK / 2.));
                let t = f32::from(on);
                if matches!(row.trail, Trail::Check(_)) {
                    c.menu_check(t, place, ink)
                } else {
                    c.menu_radio(t, place, ink)
                }
            }
        }
        let after = right < WIDTH - END;
        if !row.keys.is_empty() {
            let from = right - if after { 8. } else { 0. };
            right = c.keycaps(from, mid - 10., row.keys, |_| 0.)
        }
        if !row.aside.is_empty() {
            let wide = c.renderer().line_width(&row.aside, QUIET, 0);
            // The name is what is looked for, and has most of the row.
            let wide = wide.min(110.);
            right -= wide
                + if after || !row.keys.is_empty() {
                    8.
                } else {
                    0.
                };
            let words = line(&row.aside, right, mid - 0.5, wide + 1., QUIET, quiet);
            c.line_of(Line { weight: 0, ..words });
        }
        right
    }
    /// Room for a row of another program that is not known yet.
    fn draw_kept(&self, c: &Canvas, i: usize, mid: f32, skin: Palette) {
        let first = i == 0 || self.rows[i - 1].stand != Stand::Kept;
        if first && self.is_slow() {
            let quiet = skin.secondary_ink();
            let words = line(
                words::ASKING,
                NAME,
                mid - 0.5,
                WIDTH - NAME - END,
                TEXT,
                quiet,
            );
            c.line_of(words);
            return;
        }
        let r = c.pill(16.).min(4.);
        let wide = [118., 92., 136.][i % 3];
        let a = if skin.contrast { 0.2 } else { 0.07 };
        c.fill(20., mid - 8., 16., 16., r, WHITE, a);
        c.fill(NAME, mid - 4., wide, 8., r, WHITE, a)
    }
    /// How long the mark under the plate has been moving, for one more
    /// picture. True while it does.
    pub(super) fn play(&mut self, dt: f32, how: Manner) -> bool {
        let acts = how.plays == Some(IconMotion::Lively) || self.armed.is_some();
        let mark = self.at.and_then(|i| match self.rows.get(i)?.mark {
            Mark::Glyph(g) => Moving::gesture_of(g),
            _ => None,
        });
        let playing = mark.is_some_and(|m| self.shown < m.length()) && acts && how.plays.is_some();
        if playing {
            self.shown += dt
        }
        playing
    }
}
fn line(text: &str, x: f32, y: f32, w: f32, size: f32, ink: u32) -> Line<'_> {
    Line {
        text,
        x,
        y,
        w,
        size,
        weight: 1,
        ink,
        cut: Cut::End,
        right: false,
    }
}
