//! Search with nothing typed: a small stage. What was used last and what is
//! running stand on it as tiles, over one light that answers the pointer.
//! The quick controls are two abreast below, each with its level or switch.
use super::places::{Place, EDGE, TOP};
use super::*;

/// The light stands behind the pictures and never under a name.
const BAND: (f32, f32) = (93., 60.);
/// A tile's picture, and its middle in the tile.
const FACE: f32 = 44.;
const FACE_AT: f32 = 34.;

impl Launcher {
    fn band(&self) -> (f32, f32) {
        (self.left() - 2. * EDGE + 8., BAND.1)
    }
    /// The pointer is at `at` in the panel, or has left it. Whether the
    /// stage has to be drawn for it.
    pub fn point(&mut self, at: Option<(f32, f32)>) -> bool {
        self.pointer = at;
        let near = |(_, y): (f32, f32)| (TOP - 30.0..BAND.0 + BAND.1 + 30.).contains(&y);
        self.stage() && at.is_some_and(near)
    }
    /// Move the light on. True while there is still some of it to draw.
    pub(super) fn light_stage(&mut self, dt: f32, reduce: bool) -> bool {
        if !self.stage() && !self.light.is_lit() {
            return false;
        }
        let (left, top) = (EDGE - 4., BAND.0 - self.scroll.x);
        let at = self.pointer.filter(|_| self.stage());
        let at = at.map(|(x, y)| (x - left, y - top));
        let motion = Motion::of(&self.prefs, reduce || !self.prefs.fades);
        let size = self.band();
        self.light.step(size, at, dt, motion)
    }
    pub(super) fn draw_light(&self, c: &Canvas, p: Palette) {
        if self.stage() {
            c.light_field(
                &self.light,
                (EDGE - 4., BAND.0 - self.scroll.x),
                self.hue,
                p,
            )
        }
    }
    /// An app or a command on the stage: its picture, a mark if it is open,
    /// and its name.
    pub(super) fn tile(&self, c: &Canvas, e: &Entry, at: &Place, p: Palette) {
        let (hot, on) = (self.warmth(at.i), self.near(at));
        c.wash(
            at.x,
            at.y + 1.,
            at.w,
            at.h - 2.,
            self.plate_radius(c, p),
            hot,
        );
        let mid = at.x + at.w / 2.;
        // The picture comes a little nearer as it is chosen.
        let size = FACE + 4. * on.max(hot * 0.5);
        let (x, y) = (mid - size / 2., at.y + FACE_AT - size / 2.);
        self.icon(c, e, (x, y, size), self.sheen(at.i), p);
        if self.app(e).is_some_and(|a| !a.windows.is_empty()) {
            c.running(mid, at.y + 63., 8., false, on, p)
        }
        c.text_center(
            &self.title(e),
            at.x + 5.,
            at.y + 79.,
            at.w - 10.,
            12.5,
            1,
            if on > 0.5 || p.contrast { WHITE } else { LIGHT },
        )
    }
    /// A quick control on the stage: what it is and how it stands.
    pub(super) fn quick(&self, c: &Canvas, e: &Entry, at: &Place, p: Palette) {
        let (r, mid) = (self.plate_radius(c, p), at.y + at.h / 2.);
        c.fill(at.x, at.y + 1., at.w, at.h - 2., r, WHITE, 0.045);
        if p.contrast {
            c.ring(at.x, at.y + 1., at.w, at.h - 2., r, WHITE, 0.45, c.px)
        }
        c.wash(at.x, at.y + 1., at.w, at.h - 2., r, self.warmth(at.i));
        self.icon(c, e, (at.x + 10., mid - 14., 28.), self.sheen(at.i), p);
        let mut end = at.x + at.w - 14.;
        let name = at.x + 50.;
        let state = self.state(e);
        if let Some(k) = self.switch(e) {
            end -= 34.;
            self.bare_switch(c, k, end, mid, Hit::Toggle(at.i))
        } else if let Some(level) = self.level_of(e) {
            let weight = 1 | TABULAR;
            c.text_right(&state, end - 40., mid, 40., 12.5, weight, p.secondary_ink());
            end -= 40. + 88.;
            c.tick_gauge((end, mid - 7., 80., 14.), level, None, self.hue, p)
        } else {
            let w = (end - name) * 0.55;
            c.text_right(&state, end - w, mid, w, 12.5, 0, p.secondary_ink());
            end -= c.measure(&state, 12.5, 0).min(w)
        }
        c.text(&self.title(e), name, mid, end - name - 10., 14., 1, WHITE)
    }
}

#[test]
fn the_light_answers_the_pointer_and_goes_out() {
    let mut b = review::catalogue();
    b.prefs.interface_style = platform_win::preferences::InterfaceStyle::Dither;
    b.set("");
    b.update(1., true);
    assert!(b.stage());
    // A pointer that was there already lights nothing. One that moves does.
    assert!(b.point(Some((120., 120.))));
    assert!(!b.update(1. / 60., false));
    b.point(Some((180., 124.)));
    assert!(b.update(1. / 60., false) && b.light.is_lit());
    b.point(None);
    let mut frames = 0;
    while b.update(1. / 60., false) {
        frames += 1;
        assert!(frames < 240)
    }
    assert!(!b.light.is_lit());
    // Nothing is lit over a list, nor where motion is reduced.
    b.set("display");
    assert!(!b.point(Some((180., 124.))));
    b.set("");
    b.point(Some((120., 120.)));
    b.update(1. / 60., true);
    b.point(Some((220., 120.)));
    assert!(!b.update(1. / 60., true) && !b.light.is_lit());
}
