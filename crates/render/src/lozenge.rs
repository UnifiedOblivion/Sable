//! The raised lozenge under a selected control: a tab, a segment, a tool.
//!
//! It is the one thing on a sheet that stands above it. In Sable it is a
//! piece of the same glass, in Dither a cell of the page that has been lit,
//! and in Focus a neutral face with one edge.
use super::*;

/// A lozenge at rest is `{ x, y, w, h, r }` with nothing else set. Take `r`
/// from `concentric`, or half the height for a capsule.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lozenge {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub r: f32,
    /// Nought at rest and one while it is held down.
    pub press: f32,
    /// How fast it is moving each way, in units a second: hand it the speed
    /// of the springs that move it. Leave it at nought where motion is
    /// Balanced or Reduced.
    pub pull: (f32, f32),
}
impl Lozenge {
    /// The box it fills now, and its radius. It grows a little while it is
    /// held, and is drawn out along its way and thinner across it.
    pub fn seat(&self) -> (f32, f32, f32, f32, f32) {
        let small = self.w.min(self.h).max(0.);
        let held = self.press.clamp(0., 1.) * (small * 0.045).min(2.);
        // Most of the stretch is there at an ordinary speed, and no speed
        // takes it past a share of the lozenge's own height.
        let drawn = |v: f32| {
            let v = if v.is_finite() { v.abs() } else { 0. };
            v / (v + 900.)
        };
        let (along, down) = (drawn(self.pull.0), drawn(self.pull.1));
        let wide = held + small * (0.17 * along - 0.06 * down);
        let tall = held + small * (0.17 * down - 0.06 * along);
        (
            self.x - wide,
            self.y - tall,
            self.w + 2. * wide,
            self.h + 2. * tall,
            (self.r + wide.min(tall)).max(0.),
        )
    }
}
/// How many rows of marks fit under the words in a lit cell `h` tall. The
/// words stand in the middle, and the tail of a letter reaches this far
/// below it.
fn lit_rows(h: f32, cell: f32, px: f32) -> usize {
    const TAIL: f32 = 8.;
    let room = h / 2. - TAIL - 2. * px;
    if room >= 2. * cell {
        2
    } else {
        1
    }
}
impl Canvas<'_> {
    /// Draw the lozenge, then the control's icon or words over it. It is for
    /// the one selected control of a group. A chosen row of a list is
    /// `selection`, which lies flat.
    pub fn lozenge(&self, l: Lozenge, hue: u32, p: Palette) {
        if !(l.w > 0. && l.h > 0. && l.w.is_finite() && l.h.is_finite()) {
            return;
        }
        let press = l.press.clamp(0., 1.);
        match p.style {
            _ if p.contrast => self.framed(l, p),
            InterfaceStyle::Sable => self.thumb(l.seat(), press, hue, p),
            InterfaceStyle::Dither => self.lit_cell(l, press, hue, p),
            InterfaceStyle::Focus => self.quiet_face(l, press, p),
        }
    }
    /// Increased contrast: a plain fill inside a firm edge.
    fn framed(&self, l: Lozenge, p: Palette) {
        let _own = self.pale_scope(p.light);
        self.fill(l.x, l.y, l.w, l.h, l.r, WHITE, 0.14);
        self.edge_line(l, 0.75)
    }
    /// A hairline that lies on whole pixels just inside the box.
    fn edge_line(&self, l: Lozenge, a: f32) {
        let half = self.px / 2.;
        let (x, y) = (self.snap(l.x) + half, self.snap(l.y) + half);
        let (w, h) = (self.snap(l.w) - self.px, self.snap(l.h) - self.px);
        self.ring(x, y, w, h, (l.r - half).max(0.), WHITE, a, self.px)
    }
    /// A thumb of glass. It is clearer while it is held, and its rim lights.
    fn thumb(&self, seat: (f32, f32, f32, f32, f32), press: f32, hue: u32, p: Palette) {
        let _own = self.pale_scope(false);
        let (x, y, w, h, r) = seat;
        // The shade it casts is also what keeps pale ink clear on it.
        let depth = 5. + 4. * press;
        let shade = if p.light { 0.9 } else { 0.62 };
        self.fade(shade, || self.fall((x, y, w, h), r, depth, p.light));
        // A pale one stays white: seen through, its own shade would soil it.
        let clear = 1. - if p.light { 0.06 } else { 0.3 } * press;
        if p.light {
            let body = [
                (0., 0xffffff, 0.92),
                (0.5, 0xffffff, 0.74),
                (1., 0xffffff, 0.84),
            ];
            self.fade(clear, || self.linear(x, y, w, h, r, false, &body))
        } else {
            let body = [
                (0., 0xffffff, 0.2),
                (0.42, 0xffffff, 0.115),
                (1., 0xffffff, 0.085),
            ];
            self.fade(clear, || self.linear(x, y, w, h, r, false, &body));
        }
        // The accent lies in the foot of it, where light leaves the glass.
        let pool = [(0., hue, 1.), (0.5, hue, 0.4), (1., hue, 0.)];
        let k = if p.light { 0.15 } else { 0.2 } + 0.12 * press;
        let (at, reach) = ((x + w / 2., y + h * 1.12), (w * 0.62, h * 0.78));
        self.radial(x, y, w, h, r, at, reach, &pool, k);
        self.grain(x, y, w, h, r);
        // The rim: a bright shoulder, quiet sides, and light at the foot.
        let half = self.px / 2.;
        let (x, y, w, h) = (x + half, y + half, w - self.px, h - self.px);
        let r = (r - half).max(0.);
        if p.light {
            let line = [
                (0., 0x101a3c, 0.1),
                (0.6, 0x101a3c, 0.12),
                (1., 0x101a3c, 0.24),
            ];
            self.ring_linear(x, y, w, h, r, &line, 1., self.px);
            return;
        }
        let line = [
            (0., 0xffffff, 0.46),
            (0.34, 0xffffff, 0.12),
            (0.7, 0xffffff, 0.09),
            (1., 0xffffff, 0.24),
        ];
        self.ring_linear(x, y, w, h, r, &line, 1. + 0.5 * press, self.px);
        if let Some(s) = self.round(x, y, w, h, r) {
            let glint = [
                (0., 0xffffff, 0.8),
                (0.5, 0xffffff, 0.3),
                (1., 0xffffff, 0.),
            ];
            let k = 0.75 + 0.25 * press;
            let far = (h * 1.5, h * 0.7);
            self.lit_radial_edge(&s, (x + r * 0.4, y), far, &glint, k, self.px);
            let back = (x + w - r * 0.4, y + h);
            self.lit_radial_edge(&s, back, far, &glint, k * 0.45, self.px)
        }
    }
    /// A lit cell of the page. It does not stretch, for the page does not
    /// move: it is lit along its foot instead, further out and brighter while
    /// it is held, and a row higher where that is clear of the words.
    fn lit_cell(&self, l: Lozenge, press: f32, hue: u32, p: Palette) {
        let _own = self.pale_scope(p.light);
        let (x, y) = (self.snap(l.x), self.snap(l.y));
        let (w, h) = (self.snap(l.w), self.snap(l.h));
        let seat = Lozenge { x, y, w, h, ..l };
        self.fill(x, y, w, h, l.r, WHITE, 0.09 + 0.05 * press);
        // Marks on the grid of the current print, clear of the corners.
        const PITCH: f32 = 4.;
        let cell = self.grid(PITCH);
        let inset = self.snap((l.r * 0.6).max(3.));
        let cols = ((w - 2. * inset) / cell).floor().max(0.) as usize;
        let left = self.snap(x + (w - cols as f32 * cell) / 2.);
        let foot = self.snap(y + h - 2. * self.px);
        let rows = lit_rows(h, cell, self.px);
        let top = foot - rows as f32 * cell;
        let strong = p.dither.clamp(0.5, 1.);
        self.print(left, top, (cols, rows), PITCH, strong, |i, j| {
            let across = (i as f32 + 0.5) / cols.max(1) as f32 * 2. - 1.;
            // Held, the light spreads out to the corners.
            let light = 1. - across * across * (1. - 0.45 * press);
            let row = if j + 1 == rows {
                0.8 + 0.2 * press
            } else {
                0.7 * press
            };
            Tone::new(light * row, mix(WHITE, hue, 0.8))
        });
        self.edge_line(seat, 0.4 + 0.25 * press)
    }
    /// A neutral face with one edge. It darkens while it is held.
    fn quiet_face(&self, l: Lozenge, press: f32, p: Palette) {
        let _own = self.pale_scope(p.light);
        let fill = if p.light { 0.075 } else { 0.105 };
        self.fill(l.x, l.y, l.w, l.h, l.r, WHITE, fill + 0.05 * press);
        self.edge_line(l, 0.15)
    }
    /// The face of one key's cap, `down` from nought at rest to one when
    /// pressed. Its name is the caller's to write.
    pub fn keycap(&self, x: f32, y: f32, w: f32, h: f32, down: f32) {
        let r = 5.5_f32.min(h * 0.3);
        let face = [(0., WHITE, 0.11), (1., WHITE, 0.05)];
        self.linear(x, y, w, h, r, false, &face);
        // It is lit while it is held.
        if down > 0. {
            self.fill(x, y, w, h, r, WHITE, 0.14 * down)
        }
        let edge = [(0., WHITE, 0.2), (1., WHITE, 0.08)];
        self.ring_linear(x, y, w, h, r, &edge, 1. + 0.9 * down, self.px);
        // The lower lip. Black keeps its colour on a pale sheet, where half
        // strength would underline the key instead of seating it. A key that
        // is down has none: it stands level with the sheet.
        let lip = if self.is_pale() { 0.16 } else { 0.5 };
        if down < 1. {
            self.fill(x + r, y + h, w - 2. * r, self.px, 0., 0, lip * (1. - down))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const REST: Lozenge = Lozenge {
        x: 20.,
        y: 10.,
        w: 90.,
        h: 28.,
        r: 14.,
        press: 0.,
        pull: (0., 0.),
    };
    #[test]
    fn it_grows_while_held_and_draws_out_along_its_way() {
        assert_eq!(REST.seat(), (20., 10., 90., 28., 14.));
        let held = Lozenge { press: 1., ..REST }.seat();
        assert!(held.2 > 90. && held.3 > 28. && held.2 - 90. <= 4.);
        let fast = Lozenge {
            pull: (1800., 0.),
            ..REST
        };
        let (x, y, w, h, _) = fast.seat();
        assert!(w > 94. && h < 28.);
        // It stays about its own middle, and no speed takes it far.
        assert!((x + w / 2. - 65.).abs() < 1e-3 && (y + h / 2. - 24.).abs() < 1e-3);
        for v in [1e9, f32::INFINITY, f32::NAN, -1e9] {
            let (.., w, h, r) = Lozenge {
                pull: (v, v),
                ..REST
            }
            .seat();
            assert!(w < 102. && h < 38. && r.is_finite(), "{v}")
        }
    }
    /// The marks of a lit cell stay under the tails of the letters on it, at
    /// every height a control has and on every screen.
    #[test]
    fn a_lit_cell_leaves_its_words_alone() {
        for scale in [1f32, 1.25, 1.5, 2., 3.] {
            let px = 1. / scale;
            let cell = (4. * scale).round() * px;
            for h in [28., 30., 32., 36., 40., 48.] {
                let rows = lit_rows(h, cell, px) as f32;
                let top = h - 2. * px - rows * cell;
                assert!(top >= h / 2. + 7.5, "{h} at {scale}: {top}")
            }
            assert_eq!((lit_rows(28., cell, px), lit_rows(44., cell, px)), (1, 2))
        }
    }
    #[test]
    fn every_corner_keeps_its_gap() {
        assert_eq!(concentric(18., 6.), 12.);
        // Deeper than the corner, and on a square sheet.
        assert_eq!((concentric(8., 12.), concentric(0., 4.)), (3., 0.));
        assert_eq!(concentric(10., -2.), 10.)
    }
}
