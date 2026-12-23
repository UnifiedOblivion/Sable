//! The cards hung above the Dock: a widget telling its whole story, for as
//! long as the pointer is on its instrument or on the card. A card never
//! takes the focus. What it says and how it answers the pointer is the
//! widget's own.
use super::menu::{SKIN, WIDTH};
use super::widgets::{Action, Sources, Widget, CARD};
use platform_win::widgets::WidgetKind;
use render::*;

/// A card hung above a Dock instrument.
pub struct Card {
    pub widget: Widget,
    pub x: f32,
    pub y: f32,
    pub reveal: Spring,
    /// The display and the tile it hangs above.
    pub at: (usize, usize),
    /// When it has something else to show, by the clock of `now`.
    pub due: f64,
}
impl Card {
    pub fn new(mut widget: Widget, at: (usize, usize)) -> Self {
        // It is there because someone looks at it.
        widget.attend();
        Self {
            widget,
            x: 0.,
            y: 0.,
            reveal: Spring::default(),
            at,
            due: f64::INFINITY,
        }
    }
    /// The card for a kind of widget, in the face the user chose for it.
    pub fn of(kind: WidgetKind, s: &Sources, at: (usize, usize)) -> Self {
        Self::new(Widget::card(kind, WIDTH, s), at)
    }
    /// Whether the pointer may move onto the card and stay there.
    pub fn reachable(&self) -> bool {
        self.widget.kind != WidgetKind::Storage
    }
    fn inside(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (x - self.x, y - self.y)
    }
    /// The pointer is at (x, y) of the window, or has left the card. True
    /// when that changes what is drawn.
    pub fn point(&mut self, at: Option<(f32, f32)>) -> bool {
        let at = at.map(|at| self.inside(at));
        let changed = self.widget.point(at);
        // Off the card it is on its way to the instrument, or the card goes.
        self.widget.attend();
        changed
    }
    /// The button went down or came up at (x, y) of the window. What it
    /// asks for, once it has come up where it went down.
    pub fn click(&mut self, at: (f32, f32), down: bool) -> Option<Action> {
        let (x, y) = self.inside(at);
        if down {
            self.widget.press(x, y);
            return None;
        }
        self.widget.release(x, y)
    }
    /// Move everything on the card that is on its way somewhere.
    pub fn update(&mut self, on: bool, dt: f32, motion: Motion) -> bool {
        let still = motion == Motion::Reduced;
        self.reveal.fade(on, 0.13, 0.10, dt, still) | self.widget.update(dt, motion, SKIN.get())
    }
    /// What the card says and where it stands in its window, for a screen
    /// reader: the widget's own words.
    pub fn words(&self) -> Vec<(String, (f32, f32, f32, f32))> {
        let said = self.widget.say();
        let whole = (self.x, self.y, WIDTH, self.height());
        vec![(format!("{}, {}", said.name, said.value), whole)]
    }
    pub fn height(&self) -> f32 {
        self.widget.at.h
    }
    pub fn outline(&self) -> Outline {
        let t = self.reveal.x;
        let s = 1. - (1. - t) * 0.035;
        Outline::Round {
            x: self.x + WIDTH * (1. - s) * 0.5,
            y: self.y + 8. * (1. - t),
            w: WIDTH * s,
            h: self.height() * s,
            r: CARD * s,
        }
    }
    pub fn draw(&self, c: &Canvas, hue: u32) {
        self.draw_base(c, hue);
        self.draw_scene(c, hue)
    }
    /// The box that alone moves while the card is at rest.
    pub fn scene_box(&self) -> Option<(f32, f32, f32, f32)> {
        let (x, y, w, h) = self.widget.live()?;
        Some((self.x + x, self.y + y, w, h))
    }
    fn placed(&self, c: &Canvas, draw: impl FnOnce()) {
        let t = self.reveal.x;
        let s = 1. - (1. - t) * 0.035;
        c.local(
            self.x + WIDTH * (1. - s) * 0.5,
            self.y + 8. * (1. - t),
            s,
            || {
                c.opacity(t);
                draw();
                c.opacity(1.)
            },
        )
    }
    pub fn draw_scene(&self, c: &Canvas, hue: u32) {
        if self.scene_box().is_some() {
            let skin = SKIN.get().reading_surface();
            self.placed(c, || self.widget.draw_live(c, skin, hue))
        }
    }
    /// Everything but the scene.
    pub fn draw_base(&self, c: &Canvas, hue: u32) {
        let skin = SKIN.get().reading_surface();
        self.placed(c, || {
            sheet(c, WIDTH, self.height(), CARD, skin, 18.);
            self.widget.draw_base(c, skin, hue)
        })
    }
}
/// The sheet a widget lies on, with the light that falls on its upper edge.
pub fn sheet(c: &Canvas, w: f32, h: f32, r: f32, skin: Palette, depth: f32) {
    if skin.glass || skin.focus {
        c.sheet(0., 0., w, h, r, skin, depth)
    } else {
        c.panel(0., 0., w, h, r, skin)
    }
    let _ink = c.pale_scope(skin.light);
    c.radial(
        0.,
        0.,
        w,
        h,
        r,
        (w / 2., 0.),
        (w * 0.7, 120.),
        &[(0., WHITE, 0.05), (1., WHITE, 0.)],
        if skin.focus { 0.25 } else { 1. },
    )
}
