//! The Side Notch's outline. It grows out of the screen edge: two concave
//! shoulders lead from the edge into the body, as the Top Notch's do, and the
//! far side bellies out while the body is still on its way.
use super::*;
use render::Path::{self, Curve, Line};

type Point = (f32, f32);

impl Side {
    /// Where the outline starts, at the screen edge above the body, and the
    /// eight parts that lead round to the edge below it. Left open, it is the
    /// lit rim. Closed, it is the body.
    fn figure(&self) -> (Point, [Path; 8]) {
        let (x, y, w, h, r) = self.plate();
        let r = r.min(w - 2.).min(h / 2.).max(1.);
        let s = mix(8., 14., self.grow.x.clamp(0., 1.)).min(w - r).max(0.);
        let (far, foot) = (x + w, y + h);
        // The far corners start to turn early where there is room, so they
        // ease into the sides.
        let reach = (1.528 * r).min(w - s).min(h / 2.).max(r);
        let near = reach * (2.343 * r / reach - 1.) / 3.;
        let (mid, out) = (y + h / 2., far + self.belly());
        let run = (h / 2. - reach) * 0.45;
        let path = [
            Curve(x, y - s * 0.36, x + s * 0.27, y, x + s, y),
            Line(far - reach, y),
            Curve(far - near, y, far, y + near, far, y + reach),
            Curve(far, y + reach + run, out, mid - run, out, mid),
            Curve(out, mid + run, far, foot - reach - run, far, foot - reach),
            Curve(far, foot - near, far - near, foot, far - reach, foot),
            Line(x + s, foot),
            Curve(x + s * 0.27, foot, x, foot + s * 0.36, x, foot + s),
        ];
        let start = (x, y - s);
        if !self.right {
            return (start, path);
        }
        // The same outline on the other edge.
        let at = |x: f32| self.width() - x;
        let turned = path.map(|part| match part {
            Path::Move(x, y) => Path::Move(at(x), y),
            Line(x, y) => Line(at(x), y),
            Curve(a, b, c, d, x, y) => Curve(at(a), b, at(c), d, at(x), y),
        });
        ((at(start.0), start.1), turned)
    }
    /// How far the middle of the far side runs ahead of its corners. It
    /// follows the speed of the width, so a settled panel is straight.
    fn belly(&self) -> f32 {
        if self.calm {
            return 0.;
        }
        (self.grow.v * self.panel * 0.0035).clamp(-3.5, 5.)
    }
    pub fn outline(&self) -> Outline {
        let (start, path) = self.figure();
        let mut path = path.to_vec();
        path.push(Line(start.0, start.1));
        Outline::Path {
            x: start.0,
            y: start.1,
            path,
        }
    }
    /// The body with nothing on it: its shadow, its material and the light on
    /// its free sides. The side at the screen edge carries none.
    pub(super) fn draw_body(&self, c: &Canvas, skin: Palette) {
        let (start, path) = self.figure();
        let (Some(body), Some(rim)) = (
            c.outline(start.0, start.1, &path, true),
            c.outline(start.0, start.1, &path, false),
        ) else {
            return;
        };
        let bounds @ (x, y, w, h, r) = self.shape();
        // The shadow of a sheet that goes on past the edge.
        let past = 24.;
        let cast = if self.right {
            (x, y, w + past, h)
        } else {
            (x - past, y, w + past, h)
        };
        c.cast_shadow(&body, cast, r, 18., skin);
        let bounds = (bounds.0, bounds.1, bounds.2, bounds.3);
        if skin.glass || skin.focus || c.theme().is_some() {
            c.keyline(&rim, skin);
            c.material(&body, bounds, skin);
            return c.material_edge(&rim, bounds, skin);
        }
        c.inked(false, || {
            let foot = (0., y + h);
            c.solid(&body, skin.base, 1., 0.);
            let fill = [(0., skin.raised, 1.), (1., skin.base, 1.)];
            c.lit(&body, (0., y), foot, &fill, 1., 0.);
            // The far edge catches the light, and the light thins toward the
            // screen edge the body comes out of.
            let (near, far) = if self.right { (x + w, x) } else { (x, x + w) };
            let edge = (skin.rim.0 / 0.24).clamp(0.2, 2.2);
            let light = [(0., WHITE, 0.05), (0.6, WHITE, 0.16), (1., WHITE, 0.26)];
            c.lit(&rim, (near, 0.), (far, 0.), &light, edge, c.px);
            if skin.contrast {
                c.solid(&rim, 0xffffff, 0.4, 1.)
            }
        })
    }
    /// The tab in hand: the rim takes the accent, and a caret at either end
    /// says which way it can go.
    pub(super) fn draw_grab(&self, c: &Canvas) {
        let a = self.grab.x;
        if a <= 0. {
            return;
        }
        let (start, path) = self.figure();
        if let Some(rim) = c.outline(start.0, start.1, &path, false) {
            c.solid(&rim, self.tint, 0.9 * a, 1.4);
        }
        let (x, y, w, h, _) = self.shape();
        let cx = x + w / 2.;
        for (tip, way) in [(y + 5.5 - 2. * a, 1.), (y + h - 5.5 + 2. * a, -1.)] {
            for dx in [-3.5, 3.5] {
                c.line(cx, tip, cx + dx, tip + 3. * way, 1.5, WHITE, 0.85 * a)
            }
        }
    }
}
