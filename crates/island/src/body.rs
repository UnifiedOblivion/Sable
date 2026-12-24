//! The body of the Notch: its outline, what it is made of, and where it
//! meets the pointer.
//!
//! It is one body in every state. The part against the display's edge is
//! hardware: true black in every material, with no edge of its own. What
//! opens under that part is a sheet of the chosen material.
use super::*;

/// How tall the hardware is over an open panel. The signs stand on it.
pub(super) const HEAD: f32 = 38.;
/// The most room there is beside an open panel for its shoulders.
const ROOM: f32 = 24.;
/// The roundest a lower corner gets. What stands inside takes its own
/// corners from this one.
pub(super) const CORNER: f32 = 28.;
/// The lower corners of the hardware where a pale sheet shows behind it.
const BAR: f32 = 16.;
/// How high the open sheet stands over the desktop, and how far its sides
/// run on past the edge of the display, where their shadow has no end.
const DEPTH: f32 = 15.;
const BEYOND: f32 = 60.;
/// The middle of the Notch in its window.
pub(super) const MIDDLE: f32 = 250.;

impl Island {
    /// How far the outline runs out along the display's edge at height `h`.
    fn shoulder(&self, h: f32) -> f32 {
        let (rest, open) = match self.shoulders {
            NotchShoulder::Natural => (8., 15.),
            NotchShoulder::Tight => (4., 7.),
            NotchShoulder::Broad => (14., ROOM),
        };
        let grown = ((h - 24.) / 80.).clamp(0., 1.);
        // It spreads for a file that is held over it.
        let own = rest + (open - rest) * grown;
        own + (ROOM - own) * self.drop_bloom.x.clamp(0., 1.)
    }
    /// The radius of the lower corners. Hardware has small ones. A panel and
    /// a pill are rounder.
    fn corner(&self, h: f32) -> f32 {
        let f = self.float.x.clamp(0., 1.);
        let docked = (h * 0.36).max((h * 0.5).min(8.)).min(CORNER);
        let loose = (h * 0.5).min(CORNER);
        docked + (loose - docked) * f
    }
    /// Keep what is drawn within a body that starts at `top`, clear of its
    /// round lower corners. A change of view is made of marks and soft edges,
    /// and they must not show past the outline.
    pub(super) fn inside<'a>(&self, c: &'a Canvas<'_>, top: f32) -> ClipScope<'a> {
        let (w, h) = self.surface_size();
        let inset = (self.corner(h).min(w / 2.) * 0.34).max(1.);
        c.clip_scope(MIDDLE - w / 2. + inset, top, w - 2. * inset, h - inset)
    }
    /// The Notch's outline at this size: the radius of its lower corners,
    /// the start point and the closed path.
    ///
    /// The lower corners ease into the sides instead of meeting them at an
    /// arc's end, and the foot is two curves that meet in the middle, so it
    /// can hang while the Notch is still falling into its height.
    pub(super) fn figure(&self, w: f32, h: f32) -> (f32, (f32, f32), [Path; 9]) {
        let b = self.corner(h).min(w / 2.);
        let (start, path) = self.cut((w, h), b, (self.shoulder(h), b), self.sag());
        (b, start, path)
    }
    /// An outline with lower corners of `b`, whose upper ones run from a
    /// shoulder of `upper.0` on the display's edge to a round corner of
    /// `upper.1` once it floats. The middle of its foot hangs by `sag`.
    fn cut(
        &self,
        (w, h): (f32, f32),
        b: f32,
        upper: (f32, f32),
        sag: f32,
    ) -> ((f32, f32), [Path; 9]) {
        let f = self.float.x.clamp(0., 1.);
        let (l, r) = (MIDDLE - w / 2., MIDDLE + w / 2.);
        let (top, bottom) = (f * GAP, GAP * f + h);
        // Above zero the top corners are concave shoulders that meet the
        // screen edge. Below zero they are the round corners of a pill.
        let e =
            (upper.0 * (1. - 2. * f).max(0.) - upper.1 * (2. * f - 1.).max(0.)).clamp(b - h, h - b);
        let (k, j) = if e >= 0. { (0.36, 0.27) } else { (0.4, 0.4) };
        let rise = e.abs();
        // How far along each side a corner starts to turn. With room it
        // starts early and turns slowly at first; the middle of the turn
        // stays where a round corner of `b` has it.
        let reach = (1.528 * b).min(h - rise).min((r - l) / 2.).max(b);
        let near = reach * (2.343 * b / reach.max(0.01) - 1.) / 3.;
        let mid = (l + r) / 2.;
        let low = bottom + sag;
        let run = (mid - l - reach) * 0.45;
        (
            (l - e, top),
            [
                Line(r + e, top),
                Curve(r + e * k, top, r, top + rise * j, r, top + rise),
                Line(r, bottom - reach),
                Curve(r, bottom - near, r - near, bottom, r - reach, bottom),
                Curve(r - reach - run, bottom, mid + run, low, mid, low),
                Curve(mid - run, low, l + reach + run, bottom, l + reach, bottom),
                Curve(l + near, bottom, l, bottom - near, l, bottom - reach),
                Line(l, top + rise),
                Curve(l, top + rise * j, l - e * k, top, l - e, top),
            ],
        )
    }
    /// How far the middle of the foot runs ahead of its ends, as a drop's
    /// does. It follows the speed of the height, so a settled Notch and one
    /// without stretch have a straight foot.
    fn sag(&self) -> f32 {
        (self.size.1.v * 0.0075 * self.elasticity).clamp(-3.5, 5.5)
    }
    /// The notch outline in its window, for the glass behind it.
    pub fn outline(&self) -> Outline {
        let (w, h) = self.surface_size();
        let (_, start, path) = self.figure(w, h);
        Outline::Path {
            x: start.0,
            y: start.1,
            path: path.to_vec(),
        }
    }
    /// Whether the pointer is on the Notch.
    pub fn hit(&self, x: f32, y: f32) -> bool {
        if self.voice_targets().and_then(|t| t.control(x, y)).is_some() {
            return true;
        }
        let dx = (x - MIDDLE).abs();
        let (width, h) = self.surface_size();
        let (w, r) = (width / 2., self.corner(h));
        let f = self.float.x;
        if f > 0.5 {
            // The gap above a floating notch belongs to it, so the pointer
            // can be thrown at the screen edge. A hairline keeps a target
            // a hand can find.
            let (w, bottom) = (w.max(36.), (GAP * f + h).max(16.));
            return (0. ..bottom).contains(&y)
                && dx <= w
                && (y < bottom - r || dx < w - r || (dx - w + r).hypot(y - bottom + r) <= r);
        }
        let e = self.shoulder(h).min(h - r);
        let out = if y < e {
            e - (e * e - (e - y).powi(2)).max(0.).sqrt()
        } else {
            0.
        };
        y >= 0.
            && y < h
            && dx <= w + out
            && (y < h - r || dx < w - r || (dx - w + r).powi(2) + (y - h + r).powi(2) <= r * r)
    }
    /// Draw the body at `w` by `h`. Returns its shape and its path, for the
    /// light on its rim.
    pub(super) fn paint(
        &self,
        c: &Canvas,
        p: Palette,
        (w, h): (f32, f32),
    ) -> Option<(Shape, [Path; 9])> {
        let f = self.float.x.clamp(0., 1.);
        let (l, top) = (MIDDLE - w / 2., GAP * f);
        let (b, start, path) = self.figure(w, h);
        let body = c.outline(start.0, start.1, &path, true)?;
        let bar = self.bar.x.min(h);
        let open = ((h - bar) / 24.).clamp(0., 1.);
        // Docked and at rest it is a part of the display, which casts
        // nothing. Only what stands off the edge has a shadow.
        let stands = f.max(open);
        if stands > 0. {
            let hang = BEYOND * (1. - f);
            let r = if f > 0. { b } else { CORNER };
            c.fade(stands, || {
                c.cast_shadow(&body, (l, top - hang, w, h + hang), r, DEPTH, p)
            })
        }
        let themed = c.theme().is_some();
        if open > 0. || themed {
            // Docked, the upper edge belongs to the screen, not the sheet.
            // The polished edge waits above the outline and comes into view
            // as the notch floats free.
            let lift = 18. * (1. - f);
            c.keyline(&body, p);
            c.material(&body, (l, top - lift, w, h + lift), p);
            c.material_edge(&body, (l, top - lift, w, h + lift), p);
            self.stage_light(c, p, &body, (l, top, w, h))
        }
        if !themed {
            self.hardware(c, &body, (top, w, bar, h), p)
        }
        if p.contrast && !themed {
            // Increased contrast frames every sheet, the hardware as well.
            c.material_edge(&body, (l, top, w, h), night(p))
        }
        self.drop_light(c, &body, (l, top, w, h));
        Some((body, path))
    }
    /// The black part, down to `bar`. Over a dark sheet it runs out like
    /// smoke in glass. A pale sheet comes out from behind it, so there it
    /// keeps the round lower corners it has at rest.
    fn hardware(
        &self,
        c: &Canvas,
        body: &Shape,
        (top, w, bar, h): (f32, f32, f32, f32),
        p: Palette,
    ) {
        let _own = c.pale_scope(false);
        // The line of the sheet's own edge must not show against the black.
        let over = if p.contrast { 0. } else { 1.6 };
        if bar >= h {
            return c.solid(body, 0, 1., 0.);
        }
        if p.light {
            // The sheet has just begun to show where the two are as tall.
            let open = ((h - bar) / 24.).clamp(0., 1.);
            let bar = c.snap(top + bar) - top;
            let own = self.corner(h);
            let b = own + (BAR - own) * open;
            let upper = (self.shoulder(h), self.corner(h));
            let (start, path) = self.cut((w, bar), b.min(bar * 0.5), upper, 0.);
            let Some(black) = c.outline(start.0, start.1, &path, true) else {
                return;
            };
            // It stands over the sheet, inside the sheet's own sides.
            let left = MIDDLE - w / 2.;
            c.clip(left, top + bar - BAR, w, BAR + 14., || {
                c.fade(0.55 * open, || {
                    c.shadow(left, top - BEYOND, w, bar + BEYOND, b, 7.)
                })
            });
            c.solid(&black, 0, 1., 0.);
            if over > 0. {
                c.solid(&black, 0, 1., over)
            }
            return;
        }
        let fall = [(0., 0, 1.), (0.36, 0, 0.72), (0.7, 0, 0.22), (1., 0, 0.)];
        let (from, to) = ((0., top + bar * 0.62), (0., top + bar + 34.));
        c.lit(body, from, to, &fall, 1., 0.);
        if over > 0. {
            c.lit(body, from, to, &fall, 1., over)
        }
    }
    /// The rim lights for a file that is held over the Notch.
    fn drop_light(&self, c: &Canvas, body: &Shape, (l, top, w, h): (f32, f32, f32, f32)) {
        let bloom = self.drop_bloom.x.clamp(0., 1.);
        if bloom <= 0. {
            return;
        }
        let _own = c.pale_scope(false);
        let (near, far) = (mix(self.hue, WHITE, 0.62), mix(self.hue, WHITE, 0.3));
        c.lit(
            body,
            (l, top),
            (l + w, top + h),
            &[(0., near, 1.), (0.46, self.hue, 1.), (1., far, 1.)],
            bloom,
            1.6,
        )
    }
}
/// The palette for what stands on the hardware: the same surface, dark and
/// solid whatever the sheet under it is.
pub(super) fn night(p: Palette) -> Palette {
    Palette {
        base: 0,
        raised: 0,
        alpha: 1.,
        glass: false,
        light: false,
        ..p
    }
}
/// Draw on the hardware from here on, until the guard drops. A contrast
/// theme has no black of its own: there the Notch is one sheet in the
/// theme's colours, and what stands on it is drawn for that sheet.
pub(super) fn on_hardware<'a>(c: &'a Canvas<'_>, p: Palette) -> (PaleScope<'a>, Palette) {
    if c.theme().is_some() {
        (c.pale_scope(p.light), p)
    } else {
        (c.pale_scope(false), night(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The least and the most of the three channels in each pixel of a row.
    fn row(image: &Image, y: usize) -> impl Iterator<Item = (u8, u8)> + '_ {
        let w = image.width as usize;
        let line = &image.pixels[y * w * 4..(y + 1) * w * 4];
        line.as_chunks::<4>().0.iter().map(|p| {
            let c = [p[0], p[1], p[2]];
            (*c.iter().min().unwrap(), *c.iter().max().unwrap())
        })
    }
    /// At rest the Notch is hardware: black in every material and style, with
    /// no light on its edge and no shadow round it.
    #[test]
    fn the_resting_notch_is_true_black_and_casts_nothing() {
        let (r, _) = headless(1000, 120).unwrap();
        for &material in Material::ALL {
            for style in InterfaceStyle::ALL {
                let prefs = Preferences {
                    interface_style: *style,
                    ..Default::default()
                };
                let look = Look {
                    material,
                    ..Default::default()
                };
                let p = Palette::for_preferences(look, true, &prefs, VIOLET);
                let island = Island::default();
                let image = r
                    .snapshot(500., 60., 2., |c| {
                        c.fill(0., 0., 500., 60., 0., 0xffffff, 1.);
                        island.draw(c, p)
                    })
                    .unwrap();
                for y in 0..120 {
                    for (low, high) in row(&image, y) {
                        // Every pixel is black, white or an even step
                        // between them along the outline.
                        assert!(high - low <= 1, "{material:?} {style:?} {y}");
                    }
                }
                let beside = row(&image, 24).nth(2 * 170).unwrap();
                assert_eq!(beside, (255, 255), "{material:?} {style:?}");
                let inside = row(&image, 24).nth(500).unwrap();
                assert_eq!(inside, (0, 0), "{material:?} {style:?}");
                assert_eq!(row(&image, 0).nth(500).unwrap(), (0, 0));
            }
        }
    }
    /// Each choice of shoulder is another outline, and the pointer meets the
    /// one that is drawn.
    #[test]
    fn shoulders_answer_their_setting_and_the_pointer() {
        let at = |shoulders| Island {
            shoulders,
            ..Default::default()
        };
        let reach = |i: &Island| {
            let (w, h) = i.surface_size();
            let (_, start, _) = i.figure(w, h);
            MIDDLE - w / 2. - start.0
        };
        let [natural, tight, broad] = [
            NotchShoulder::Natural,
            NotchShoulder::Tight,
            NotchShoulder::Broad,
        ]
        .map(at);
        assert!(reach(&tight) < reach(&natural) && reach(&natural) < reach(&broad));
        for i in [&natural, &tight, &broad] {
            let left = MIDDLE - i.surface_size().0 / 2.;
            assert!(i.hit(left - reach(i) + 1., 0.));
            assert!(!i.hit(left - reach(i) - 1., 0.));
            assert!(i.hit(left + 1., 13.) && !i.hit(left - 1., 14.5));
        }
    }
    /// The page draws the body of its preview itself, with these numbers.
    #[test]
    fn settings_draws_the_same_shoulders() {
        let page = include_str!("../../../ui/src/NotchPreview.svelte");
        for shoulders in [
            NotchShoulder::Tight,
            NotchShoulder::Natural,
            NotchShoulder::Broad,
        ] {
            let i = Island {
                shoulders,
                ..Default::default()
            };
            let pair = format!("{shoulders:?}: [{}, {}]", i.shoulder(24.), i.shoulder(104.));
            assert!(page.contains(&pair), "{pair}")
        }
        assert!(page.contains(&format!("const GAP = {GAP}, HEAD = {HEAD}, ")))
    }
    /// The shoulders and the shadow of the largest panel stay in the window.
    #[test]
    fn an_open_panel_keeps_inside_its_window() {
        for shoulders in [NotchShoulder::Natural, NotchShoulder::Broad] {
            let mut i = Island {
                shoulders,
                state: State::Expanded,
                ..Default::default()
            };
            i.drop_bloom = Spring::new(1.);
            let (_, start, _) = i.figure(452., 244.);
            assert!(start.0 >= 0., "{}", start.0)
        }
    }
}
