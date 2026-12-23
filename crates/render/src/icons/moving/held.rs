//! What a tool's mark does for as long as the pointer stays on its tile.
//!
//! The surface owns both numbers: a spring that is nought at rest, and a
//! clock that runs only while something is held. At nought the mark is the
//! still one.
use super::*;

/// Pose `g` at `amp` of the way out. `whole` moves parts by whole pixels,
/// for a surface whose grid never moves.
fn held(g: Glyph, (amp, t): (f32, f32), size: f32, fit: Fit, whole: bool) -> Pose {
    let mut p = Pose::new(fit);
    let k = fit.k;
    let by = |v: f32| if whole { (v * k).round() / k } else { v };
    let still = (0., 1., 1.);
    let (frame, own) = family::parts(g, size);
    match (g, own) {
        // The bars speak.
        (Glyph::Wave, [Comb(x, y, pitch, wide, tall)]) => {
            let mut i = 0.;
            fit.comb((*x, *y), *pitch, *wide, tall, |(x, y, w, h)| {
                let beat = (t * 8.1 - i * 1.2_f32).sin();
                let grown = (h * (1. + amp * (0.1 + 0.34 * beat))).max(w);
                // By two pixels at a time, so a bar keeps its middle.
                let grown = if whole {
                    h + ((grown - h) / 2.).round() * 2.
                } else {
                    grown
                };
                let top = y + (h - grown) / 2. + fit.shift.1;
                p.boxed((x + fit.shift.0, top, w, grown), 1.7 * k, 1., 0.);
                i += 1.
            })
        }
        // The frame opens and its button is ready to press.
        (Glyph::Camera, _) => {
            let far = by(1.2 * amp);
            for (corner, (x, y)) in frame
                .iter()
                .zip([(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)])
            {
                p.about((12., 12.), still, (x * far, y * far), |p| p.part(corner))
            }
            let near = 1. + 0.16 * amp;
            p.about((12., 12.), (0., near, near), (0., 0.), |p| p.part(&own[0]))
        }
        // The glass leans toward what is under it.
        (Glyph::Search, _) => p.about((12., 12.), (-11. * amp, 1., 1.), (0., 0.), |p| {
            for part in own {
                match part {
                    Arc(x, y, ..) => {
                        p.about((*x, *y), (34. * amp, 1., 1.), (0., 0.), |p| p.part(part))
                    }
                    _ => p.part(part),
                }
            }
        }),
        // One tooth on, where it looks as it did.
        (Glyph::Gear, _) => p.about((12., 12.), (60. * amp, 1., 1.), (0., 0.), |p| {
            p.all((frame, own))
        }),
        // Its light blinks as it is read.
        (Glyph::Drive, _) => {
            for part in own {
                match part {
                    Dot(..) => p.faded(1. - amp * (0.4 - 0.4 * (t * 7.).cos()), |p| p.part(part)),
                    _ => p.part(part),
                }
            }
        }
        // Waves leave the cone one after the other.
        (Glyph::Volume | Glyph::VolumeLow, _) => {
            for (i, part) in own.iter().enumerate() {
                let i = i as f32;
                let far = by(amp * 0.5 * (1. - (t * 5. - i * 1.1).cos()) * i.min(1.));
                p.about((12., 12.), still, (far, 0.), |p| p.part(part))
            }
        }
        // The notes sway.
        (Glyph::Music, _) => {
            let lean = amp * (5. - 9. * (t * 4.2).cos());
            p.about((12., 4.), (lean, 1., 1.), (0., 0.), |p| p.all((frame, own)))
        }
        // Play comes forward, and so does the button.
        (Glyph::Film | Glyph::Record, _) => {
            for part in own {
                let near = match part {
                    Solid(..) | Dot(..) => 1. + 0.2 * amp,
                    _ => 1.,
                };
                p.about((12., 12.), (0., near, near), (0., 0.), |p| p.part(part))
            }
        }
        // The two stars trade their light.
        (Glyph::Sparkles, [big, small]) => {
            let glint = amp * (0.5 - 0.5 * (t * 4.).cos());
            let near = 1. - 0.12 * glint;
            p.about((10.2, 13.), (10. * amp, near, near), (0., 0.), |p| {
                p.part(big)
            });
            let near = 1. + 0.3 * glint;
            p.about((18.6, 5.8), (0., near, near), (0., 0.), |p| p.part(small))
        }
        _ => {
            let near = 1. + 0.06 * amp;
            p.about((12., 12.), (0., near, near), (0., 0.), |p| {
                p.all((frame, own))
            })
        }
    }
    p
}

impl Canvas<'_> {
    /// Draw a mark held at `amp` and `t`. `free` lets it pass between pixels
    /// while the tile under it grows. `drop` is how far below it its shadow
    /// falls, or nought for none.
    pub(in crate::icons) fn held(
        &self,
        g: Glyph,
        (amp, t): (f32, f32),
        (x, y, size): (f32, f32, f32),
        n: u32,
        (free, whole): (bool, bool),
        drop: f32,
    ) {
        if amp.abs() < 0.004 {
            if drop > 0. {
                self.fade(SHADOW.1, || {
                    self.glyph_seated(g, x, y + drop, size, SHADOW.0, free)
                })
            }
            return self.glyph_seated(g, x, y, size, n, free);
        }
        let seat = self.glyph_seat(g, x, y, size, free);
        let whole = whole && !seat.fit.is_free();
        let shift = seat.fit.shift;
        let at = (
            seat.at.0 - shift.0 * seat.scale,
            seat.at.1 - shift.1 * seat.scale,
        );
        let pose = held(g, (amp, t), seat.size, seat.fit, whole);
        self.local(at.0, at.1, seat.scale, || {
            self.posed(&pose, seat.fit.stroke, n, drop / seat.scale)
        })
    }
}
