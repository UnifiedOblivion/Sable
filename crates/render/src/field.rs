//! Light for empty space, and the ring that marks a success.
//!
//! A `LightField` remembers where the pointer has been and forgets it again.
//! It is decoration: keep it out from under words. It is nothing in Focus,
//! in increased contrast and when motion is reduced.
use super::board::{chance, unit, Inks};
use super::halftone::threshold;
use super::*;

/// The memory of a field is this coarse, in the canvas's units. Drawing
/// reads between its cells.
const CELL: f32 = 8.;
/// How far from the pointer its light falls.
const REACH: f32 = 38.;

/// Where the pointer has been in one box, and how long ago. Kept by the
/// surface that draws it. It takes memory only once it is first lit.
#[derive(Default)]
pub struct LightField {
    heat: Vec<f32>,
    cells: (usize, usize),
    size: (f32, f32),
    last: Option<(f32, f32)>,
    clock: f32,
    owed: f32,
    lit: bool,
    frame: u32,
}
impl LightField {
    /// Move on by `dt`, with the pointer's place in the box or none while it
    /// is elsewhere. Returns whether there is still light to draw. Once it
    /// says no, stop calling until the pointer moves again: a pointer that
    /// holds still lets the light go out.
    pub fn step(
        &mut self,
        size: (f32, f32),
        pointer: Option<(f32, f32)>,
        dt: f32,
        motion: Motion,
    ) -> bool {
        if motion == Motion::Reduced || !(size.0 >= CELL && size.1 >= CELL) {
            self.last = None;
            self.frame += u32::from(std::mem::take(&mut self.lit));
            return false;
        }
        let pointer = pointer.filter(|(x, y)| {
            let near = |v: f32, end: f32| (-REACH..end + REACH).contains(&v);
            near(*x, size.0) && near(*y, size.1)
        });
        let moved = pointer.filter(|at| self.last != Some(*at));
        // The first touch lights nothing: a field does not flash when a
        // surface opens under a pointer that was there already.
        let from = std::mem::replace(&mut self.last, pointer);
        if let (Some(from), Some(to)) = (from, moved) {
            self.seat(size);
            self.touch(from, to)
        }
        if !self.lit {
            return false;
        }
        self.owed += dt.clamp(0., 0.1);
        // Balanced lets the light go in steps, thirty to a second.
        if motion == Motion::Balanced && self.owed < 1. / 31. {
            return true;
        }
        let dt = std::mem::take(&mut self.owed);
        self.clock += dt;
        let (keep, lose) = ((-dt * 1.7).exp(), dt * 0.09);
        self.lit = false;
        for v in &mut self.heat {
            if *v > 0. {
                *v = (*v * keep - lose).max(0.);
                self.lit |= *v > 0.
            }
        }
        self.frame += 1;
        self.lit
    }
    /// Whether anything is lit.
    pub fn is_lit(&self) -> bool {
        self.lit
    }
    /// Changes with the picture. A surface that draws nothing else can skip
    /// a frame in which this is what it was.
    pub fn frame(&self) -> u32 {
        self.frame
    }
    fn seat(&mut self, size: (f32, f32)) {
        let cells = (
            (size.0 / CELL).ceil() as usize + 1,
            (size.1 / CELL).ceil() as usize + 1,
        );
        self.size = size;
        if self.cells != cells {
            self.cells = cells;
            self.heat.clear();
            self.heat.resize(cells.0 * cells.1, 0.)
        }
    }
    /// Light every cell near the way from one place to the next.
    fn touch(&mut self, from: (f32, f32), to: (f32, f32)) {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let long = (dx * dx + dy * dy).max(1e-6);
        for (n, heat) in self.heat.iter_mut().enumerate() {
            let (x, y) = (
                (n % self.cells.0) as f32 * CELL - from.0,
                (n / self.cells.0) as f32 * CELL - from.1,
            );
            let t = ((x * dx + y * dy) / long).clamp(0., 1.);
            let away = (x - t * dx).hypot(y - t * dy) / REACH;
            let light = (1. - away * away).max(0.);
            // Where it has been longest ago along the way is the faintest.
            *heat = heat.max(light * light * (0.7 + 0.3 * t))
        }
        self.lit = true
    }
    /// The light at a place in the box.
    fn at(&self, x: f32, y: f32) -> f32 {
        let (x, y) = ((x / CELL).max(0.), (y / CELL).max(0.));
        let (i, j) = (x as usize, y as usize);
        if i + 1 >= self.cells.0 || j + 1 >= self.cells.1 {
            return 0.;
        }
        let (u, v) = (x - i as f32, y - j as f32);
        let cell = |i: usize, j: usize| self.heat[j * self.cells.0 + i];
        let row = |j| cell(i, j) + (cell(i + 1, j) - cell(i, j)) * u;
        row(j) + (row(j + 1) - row(j)) * v
    }
}
/// A web of light on the floor of clear water: bright where two slow waves
/// cross nought together.
fn caustic(x: f32, y: f32, t: f32) -> f32 {
    let a = (x * 0.062 + 1.7 * (y * 0.047 + t * 0.8).sin() + t * 0.5).sin();
    let b = (y * 0.074 + 1.6 * (x * 0.039 - t * 0.7).sin() - t * 0.4).sin();
    let line = (1. - (a + b).abs() * 0.9).max(0.);
    line * line * line
}
/// The width of a cell a wide light is printed in. A character needs more
/// room than a point.
fn wide_pitch(pattern: DitherPattern) -> f32 {
    match pattern {
        DitherPattern::Glyphs => 10.,
        DitherPattern::Cells => 7.,
        _ => 6.,
    }
}

impl Canvas<'_> {
    /// Draw a field with its corner at (x, y): marks of the print in Dither,
    /// light through water in Sable. Draw it on the bare sheet, before any
    /// content. `hue` colours the newest of it.
    pub fn light_field(&self, f: &LightField, (x, y): (f32, f32), hue: u32, p: Palette) {
        if !f.lit || p.contrast || p.style == InterfaceStyle::Focus {
            return;
        }
        let ink = Inks::of(p, hue);
        if p.style == InterfaceStyle::Dither {
            let pattern = self.r.pattern();
            let pitch = self.grid(wide_pitch(pattern));
            let size = ((f.size.0 / pitch) as usize, (f.size.1 / pitch) as usize);
            let glyphs = pattern == DitherPattern::Glyphs;
            let step = (f.clock * 5.) as u32;
            return self.print(x, y, size, pitch, p.dither.min(1.), |i, j| {
                let heat = f.at((i as f32 + 0.5) * pitch, (j as f32 + 0.5) * pitch);
                if heat <= 0.02 {
                    return Tone::NONE;
                }
                // The edge of the light is as uneven as a cloud's, and a
                // character here and there changes its mind.
                let grain = chance((j * 251 + i) as u32 + if glyphs { step / 3 } else { 0 });
                let light = heat * (0.5 + 0.62 * grain) - 0.1 * threshold(i, j);
                Tone::new(
                    light * 0.9,
                    mix(mix(ink.ink, hue, 0.55), ink.hot, heat * heat),
                )
            });
        }
        // Water has no fine detail, so a quarter of the size will do.
        const STEP: f32 = 4.;
        let size = ((f.size.0 / STEP) as usize, (f.size.1 / STEP) as usize);
        let light = if p.light { 0xffffff } else { ink.hot };
        let strength = if p.light { 0.75 } else { 0.3 };
        self.wash_of(size, (x, y, f.size.0, f.size.1), |i, j| {
            let (u, v) = ((i as f32 + 0.5) * STEP, (j as f32 + 0.5) * STEP);
            let heat = f.at(u, v);
            if heat <= 0.004 {
                return Tone::NONE;
            }
            let web = caustic(u, v, f.clock);
            Tone::new(
                heat * (0.1 + 0.9 * web) * strength,
                mix(light, hue, 0.5 * (1. - web)),
            )
        })
    }

    /// The ring of a success: it leaves `at` in the accent, passes through
    /// whatever is there and is gone. Draw it over the content of the box
    /// `area`, whose corners are `r` round, for `RIPPLE` seconds of `t` from
    /// nought to one. Skip it where motion is reduced.
    pub fn success_ripple(
        &self,
        at: (f32, f32),
        area: (f32, f32, f32, f32),
        r: f32,
        t: f32,
        hue: u32,
        p: Palette,
    ) {
        let (x, y, w, h) = area;
        let t = unit(t);
        if t <= 0. || t >= 1. || w <= 0. || h <= 0. {
            return;
        }
        let far = (at.0 - x)
            .max(x + w - at.0)
            .hypot((at.1 - y).max(y + h - at.1));
        // It sets out fast and is still moving when it goes.
        let front = far * (1. - (1. - t) * (1. - t)) * 1.12;
        let strength = (1. - t).powf(1.3) * (t * 14.).min(1.);
        let ink = Inks::of(p, hue);
        match p.style {
            _ if p.contrast => self.clip(x, y, w, h, || {
                self.circle(at.0, at.1, front, front, hue, strength, 2.)
            }),
            InterfaceStyle::Focus => self.clip(x, y, w, h, || {
                self.circle(at.0, at.1, front, front, WHITE, strength * 0.4, self.px)
            }),
            InterfaceStyle::Sable => {
                // The crest of a wave in the sheet: lit on its near side, a
                // breath of shade behind it, and colour at the very edge.
                let crest = [
                    (0., hue, 0.),
                    (0.6, hue, 0.),
                    (0.8, hue, 0.2),
                    (0.9, ink.hot, 0.62),
                    (0.95, hue, 0.4),
                    (1., hue, 0.),
                ];
                let reach = front.max(8.);
                self.inked(false, || {
                    self.radial(x, y, w, h, r, at, (reach, reach), &crest, strength)
                })
            }
            InterfaceStyle::Dither => {
                let pitch = self.grid(6.);
                let size = ((w / pitch) as usize, (h / pitch) as usize);
                let (left, top) = (
                    x + (w - size.0 as f32 * pitch) / 2.,
                    y + (h - size.1 as f32 * pitch) / 2.,
                );
                let wide = (far * 0.2).clamp(18., 60.);
                self.print(left, top, size, pitch, 1., |i, j| {
                    let (u, v) = (
                        left + (i as f32 + 0.5) * pitch,
                        top + (j as f32 + 0.5) * pitch,
                    );
                    let behind = (front - (u - at.0).hypot(v - at.1)) / wide;
                    if !(0. ..=1.).contains(&behind) || outside((u - x, v - y), (w, h), r) {
                        return Tone::NONE;
                    }
                    // A hard front with a tail that thins in the tile's order.
                    let light = (1. - behind) * strength;
                    if light < threshold(i, j) * 0.7 {
                        return Tone::NONE;
                    }
                    Tone::new(light, mix(hue, ink.hot, (1. - behind * 3.).max(0.)))
                })
            }
        }
    }
}
/// How long a ripple lasts, in seconds.
pub const RIPPLE: f32 = 0.7;
/// Whether a place in a box lies past one of its round corners.
fn outside((u, v): (f32, f32), (w, h): (f32, f32), r: f32) -> bool {
    let (du, dv) = ((r - u).max(u - (w - r)), (r - v).max(v - (h - r)));
    du > 0. && dv > 0. && du.hypot(dv) > r - 2.
}

#[cfg(test)]
mod tests {
    use super::*;
    fn stroke(f: &mut LightField, motion: Motion) {
        for n in 0..20 {
            f.step(
                (240., 120.),
                Some((20. + n as f32 * 9., 60.)),
                1. / 60.,
                motion,
            );
        }
    }
    /// It lights where the pointer went, goes out by itself, and says so.
    #[test]
    fn a_field_lights_and_settles() {
        for motion in [Motion::Full, Motion::Balanced] {
            let mut f = LightField::default();
            // A pointer that was there before it lights nothing.
            assert!(!f.step((240., 120.), Some((90., 60.)), 0.016, motion));
            stroke(&mut f, motion);
            assert!(f.is_lit());
            assert!(f.at(180., 60.) > 0.5 && f.at(30., 60.) < f.at(180., 60.));
            assert_eq!(f.at(120., 4.), 0.);
            let mut frames = 0;
            // The pointer stays, and holds still.
            while f.step((240., 120.), Some((191., 60.)), 1. / 60., motion) {
                frames += 1;
                assert!(frames < 200)
            }
            assert!(frames > 40, "{frames}");
            assert!(f.heat.iter().all(|v| *v == 0.))
        }
        let mut f = LightField::default();
        stroke(&mut f, Motion::Reduced);
        assert!(!f.is_lit() && f.heat.is_empty());
    }
    /// Half the frames of Balanced are the picture before them.
    #[test]
    fn balanced_steps_at_half_rate() {
        let count = |motion| {
            let mut f = LightField::default();
            stroke(&mut f, motion);
            let start = f.frame();
            for _ in 0..30 {
                f.step((240., 120.), None, 1. / 60., motion);
            }
            f.frame() - start
        };
        assert_eq!((count(Motion::Full), count(Motion::Balanced)), (30, 15));
    }
    #[test]
    fn a_ripple_leaves_and_is_gone() {
        let (r, _) = headless(8, 8).unwrap();
        for style in [
            InterfaceStyle::Sable,
            InterfaceStyle::Dither,
            InterfaceStyle::Focus,
        ] {
            let p = Palette {
                style,
                ..Palette::solid(0, 0)
            };
            let lit = |t: f32, near: bool| {
                let image = r
                    .snapshot(200., 80., 1., |c| {
                        c.success_ripple((20., 40.), (0., 0., 200., 80.), 12., t, VIOLET, p)
                    })
                    .unwrap();
                let half = if near { 0..60 } else { 140..200 };
                let rows = image.pixels.as_chunks::<{ 200 * 4 }>().0.iter();
                rows.flat_map(|row| row[half.start * 4..half.end * 4].iter().skip(3).step_by(4))
                    .map(|a| *a as u32)
                    .sum::<u32>()
            };
            assert_eq!((lit(0., true), lit(1., false)), (0, 0));
            assert!(lit(0.12, true) > 0 && lit(0.12, false) == 0, "{style:?}");
            assert!(lit(0.6, false) > lit(0.6, true), "{style:?}")
        }
    }
}
