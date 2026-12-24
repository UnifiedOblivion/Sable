//! The marks that make a style: its folder, its choice, its gauge and its
//! figures.
use super::{line, Skin};
use crate::Rect;
use render::{
    mix, Canvas, Glyph, InterfaceStyle, Line, Path, RingGauge, Tone, INK, TABULAR, WHITE,
};

fn key(kind: u64, a: u32, b: u32) -> u64 {
    kind << 56 ^ (a as u64) << 28 ^ b as u64
}
/// The corners of a chosen row, by style.
pub fn corner(c: &Canvas, s: &Skin, h: f32) -> f32 {
    match s.body.style {
        InterfaceStyle::Dither => 0.,
        InterfaceStyle::Focus => 4.,
        InterfaceStyle::Sable => c.pill(h).min(8.),
    }
}
/// The face of something that can be pressed.
pub fn face(c: &Canvas, s: &Skin, at: Rect, a: f32) {
    let r = c.pill(at.h);
    c.fill(at.x, at.y, at.w, at.h, r, WHITE, a);
    if s.is(InterfaceStyle::Sable) && !s.body.contrast {
        c.ring(at.x, at.y, at.w, at.h, r, WHITE, a * 0.5, c.px)
    }
}
/// Where the keyboard is.
pub fn ring(c: &Canvas, s: &Skin, at: Rect) {
    let r = c.pill(at.h);
    let (hue, a) = match c.theme() {
        Some(t) => (t.text, 1.),
        None => (mix(s.hue, WHITE, 0.35), 0.95),
    };
    let at = at.grown(-1.);
    c.ring(at.x, at.y, at.w, at.h, r, hue, a, 2.)
}
/// The keyboard's place among the rows, where the row is not the only one
/// chosen.
pub fn cursor(c: &Canvas, s: &Skin, at: Rect, active: bool) {
    let r = corner(c, s, at.h);
    let hue = c.theme().map_or(s.hue, |t| t.text);
    let a = if active { 0.9 } else { 0.45 };
    if s.is(InterfaceStyle::Dither) || c.theme().is_some() {
        // Dashes on whole pixels.
        let at = Rect::new(c.snap(at.x), c.snap(at.y), at.w, at.h);
        c.dashed(at.x + 1., at.y + 1., at.w - 2., at.h - 2., r, hue, a, 0.)
    } else {
        c.ring(at.x + 0.5, at.y + 0.5, at.w - 1., at.h - 1., r, hue, a, 1.)
    }
}
/// What a run of chosen rows lies on. `light` is where the pointer is, for
/// the lens that has light in it.
pub fn chosen(c: &Canvas, s: &Skin, at: Rect, row: f32, light: Option<(f32, f32)>, active: bool) {
    if let Some(theme) = c.theme() {
        return c.inked(false, || {
            c.fill(at.x, at.y, at.w, at.h, 0., theme.highlight, 1.)
        });
    }
    let r = corner(c, s, at.h);
    let strength = if active { 1. } else { 0.55 };
    match s.body.style {
        InterfaceStyle::Sable => c.fade(strength, || {
            c.selection(at.x, at.y, at.w, at.h, r, s.hue, s.sheet);
            // The light of the pointer pools in the lens and moves with it.
            if let Some((x, y)) = light {
                let pool = [
                    (0., 0xffffff, 1.),
                    (0.5, 0xffffff, 0.34),
                    (1., 0xffffff, 0.),
                ];
                c.inked(false, || {
                    let a = if s.sheet.light { 0.5 } else { 0.1 };
                    c.radial(at.x, at.y, at.w, at.h, r, (x, y), (180., 56.), &pool, a)
                })
            }
        }),
        InterfaceStyle::Dither => {
            let a = if s.body.light { 0.1 } else { 0.085 };
            c.fill(at.x, at.y, at.w, at.h, 0., WHITE, a * strength);
            let rows = (at.h / row).round() as usize;
            for i in 0..rows {
                printed_edge(c, s, at.x, at.y + i as f32 * row, row, active)
            }
        }
        InterfaceStyle::Focus => {
            let a = if s.body.light { 0.075 } else { 0.1 };
            c.fill(at.x, at.y, at.w, at.h, r, WHITE, a * strength)
        }
    }
    if s.body.contrast {
        c.ring(at.x, at.y, at.w, at.h, r, WHITE, 0.6, c.px)
    }
}
/// A column of dots at the left edge of a row, and the print that fades from
/// it into the flat fill.
fn printed_edge(c: &Canvas, s: &Skin, x: f32, y: f32, row: f32, active: bool) {
    const WIDE: f32 = 120.;
    let hue = if active { s.hue } else { s.quiet() };
    let k = key(1, hue, row as u32 | (s.body.pattern as u32) << 8);
    c.stamp(k, (x, y), (WIDE, row), |c| {
        // Cells that meet the next row's without a seam.
        let pitch = row / (row / 4.).round();
        let cell = c.grid(pitch);
        let size = ((WIDE / cell) as usize, (row / cell).round() as usize);
        let light = |i: usize, j: usize| {
            if i == 0 {
                return 1.;
            }
            let far = i as f32 / size.0 as f32;
            let tone = 0.62 * (1. - far).powi(3);
            // One by one the dots drop out on their way.
            let order = ((i * 5 + j * 3) % 8) as f32 / 8.;
            if tone < 0.05 + order * 0.2 {
                0.
            } else {
                tone
            }
        };
        c.print(0., 0., size, pitch, 1., |i, j| Tone::new(light(i, j), hue))
    })
}
/// The grid that fades in below the places at the side, down to the foot.
pub fn grid(c: &Canvas, s: &Skin, at: Rect) {
    let pitch = 8.;
    let cell = c.grid(pitch);
    let rows = ((at.h / cell) as usize).min(26);
    if rows < 3 {
        return;
    }
    let size = ((at.w / cell) as usize, rows);
    let k = key(2, s.body.light as u32, (size.0 << 8 | rows) as u32);
    let high = rows as f32 * cell;
    c.stamp(k, (at.x, at.foot() - high), (at.w, high), |c| {
        let ink = s.quiet();
        c.print(0., 0., size, pitch, 1., |_, j| {
            let up = (j as f32 + 0.5) / rows as f32;
            Tone::new(0.3 * up * up, ink)
        })
    })
}
/// The folder of the style, `size` high and wide.
pub fn folder(c: &Canvas, s: &Skin, x: f32, y: f32, size: f32, alpha: f32) {
    if c.theme().is_some() {
        let ink = c.theme().map_or(WHITE, |t| t.text);
        return c.glyph_stamp(Glyph::Folder, x, y, size, ink);
    }
    c.fade(alpha, || match s.body.style {
        InterfaceStyle::Focus => c.glyph_stamp(Glyph::Folder, x, y, size, s.quiet()),
        InterfaceStyle::Sable => c.stamp(key(3, s.hue, 0), (x, y), (size, size), |c| {
            glass_folder(c, size, s.hue)
        }),
        InterfaceStyle::Dither => {
            let k = key(4, s.hue, s.body.pattern as u32);
            c.stamp(k, (x, y), (size, size), |c| dotted_folder(c, size, s.hue))
        }
    })
}
/// Two sheets of glass: the back with its tab, and the front leaning on it.
fn glass_folder(c: &Canvas, size: f32, hue: u32) {
    let k = size / 16.;
    let r = 1.8 * k;
    c.inked(false, || {
        let back = [
            Path::Move(1. * k + r, 2.2 * k),
            Path::Line(5.6 * k, 2.2 * k),
            Path::Curve(6.3 * k, 2.2 * k, 6.6 * k, 2.5 * k, 7. * k, 3. * k),
            Path::Line(7.7 * k, 3.9 * k),
            Path::Line(15. * k - r, 3.9 * k),
            Path::Curve(
                15. * k - r * 0.45,
                3.9 * k,
                15. * k,
                3.9 * k + r * 0.45,
                15. * k,
                3.9 * k + r,
            ),
            Path::Line(15. * k, 12. * k),
            Path::Line(1. * k, 12. * k),
            Path::Line(1. * k, 2.2 * k + r),
            Path::Curve(
                1. * k,
                2.2 * k + r * 0.45,
                1. * k + r * 0.45,
                2.2 * k,
                1. * k + r,
                2.2 * k,
            ),
        ];
        if let Some(shape) = c.path_shape(0., 0., &back, true) {
            let deep = mix(hue, INK, 0.42);
            c.lit(
                &shape,
                (0., 2. * k),
                (0., 10. * k),
                &[(0., mix(hue, WHITE, 0.12), 1.), (1., deep, 1.)],
                1.,
                0.,
            )
        }
        let (x, y, w, h) = (1. * k, 5.6 * k, 14. * k, 8.2 * k);
        c.linear(
            x,
            y,
            w,
            h,
            r,
            false,
            &[
                (0., mix(hue, WHITE, 0.46), 0.97),
                (0.5, mix(hue, WHITE, 0.16), 0.97),
                (1., mix(hue, INK, 0.1), 0.97),
            ],
        );
        c.ring_linear(
            x,
            y,
            w,
            h,
            r,
            &[
                (0., 0xffffff, 0.72),
                (0.35, 0xffffff, 0.16),
                (1., 0xffffff, 0.1),
            ],
            1.,
            c.px,
        )
    })
}
/// The outline of a folder on a grid of cells, lit from its upper edge.
fn dotted_folder(c: &Canvas, size: f32, hue: u32) {
    let pixels = size / c.px;
    // Small ones keep five or six cells across, or no outline is left.
    let pitch = (pixels / 5.6).round().clamp(3., 5.) * c.px;
    let cell = c.grid(pitch);
    let cols = ((size + 0.01) / cell) as usize;
    let rows = (cols as f32 * 0.86).round() as usize;
    let tab = (cols as f32 * 0.45).round() as usize;
    let (x, y) = (
        (size - cols as f32 * cell) / 2.,
        (size - rows as f32 * cell) / 2.,
    );
    c.inked(false, || {
        c.print(x, y, (cols, rows), pitch, 1., |i, j| {
            if j == 0 {
                return if i < tab {
                    Tone::new(0.72, hue)
                } else {
                    Tone::NONE
                };
            }
            let down = (j - 1) as f32 / (rows - 1).max(1) as f32;
            let light = 1. - 0.5 * down;
            Tone::new(light, mix(hue, WHITE, 0.3 * (1. - down)))
        })
    })
}
/// How full a drive is. It says so in the style's own way.
pub fn gauge(c: &Canvas, s: &Skin, at: Rect, used: f32) {
    let full = used > 0.9;
    let hue = if full { 0xf0a020 } else { s.hue };
    match s.body.style {
        InterfaceStyle::Sable => c.ring_gauge(
            RingGauge {
                x: at.x + at.w / 2.,
                y: at.mid(),
                r: at.h / 2. - 2.,
                width: 2.5,
                value: used,
                done: 0.,
            },
            None,
            hue,
            s.body,
        ),
        InterfaceStyle::Dither => {
            // Cells on whole pixels, one apart.
            let (cell, gap) = (c.snap(5.).max(c.px * 3.), c.snap(1.5).max(c.px));
            let n = ((at.w + gap) / (cell + gap)) as usize;
            let lit = ((used * n as f32).round() as usize).clamp(1, n);
            let (x, y) = (c.snap(at.x), c.snap(at.mid() - cell / 2.));
            for i in 0..n {
                let (n, a) = if i < lit { (hue, 0.95) } else { (WHITE, 0.14) };
                c.fill(x + i as f32 * (cell + gap), y, cell, cell, 0., n, a)
            }
        }
        InterfaceStyle::Focus => {
            let y = c.snap(at.mid() - 1.);
            c.fill(at.x, y, at.w, 2., 1., WHITE, 0.14);
            let ink = if full { hue } else { s.quiet() };
            c.fill(at.x, y, (at.w * used).max(2.), 2., 1., ink, 1.)
        }
    }
}
/// A line with a count in it. Dither sets the count in points where they are
/// large enough to be points. Returns how wide it came out.
pub fn figure(c: &Canvas, s: &Skin, text: &str, x: f32, y: f32, right: bool) -> f32 {
    let ink = s.quiet();
    let plain = |x: f32, right: bool, text: &str, ink: u32| {
        c.line_of(Line {
            weight: TABULAR,
            right,
            ..line(text, if right { x - 400. } else { x }, y, 400., 12., ink)
        })
    };
    const HIGH: f32 = 12.;
    let n = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(0);
    if n == 0 || !s.is(InterfaceStyle::Dither) || !c.points_fit(HIGH) || c.theme().is_some() {
        return plain(x, right, text, ink);
    }
    let (count, rest) = text.split_at(n);
    let high = c.matrix_height(HIGH);
    let wide = c.matrix_width(count, HIGH);
    let rest = rest.trim_start();
    let after = c.renderer().line_width(rest, 12., TABULAR);
    let whole = wide + 6. + after;
    let from = if right { x - whole } else { x };
    c.matrix_text(count, from, y - high / 2., HIGH, WHITE, None);
    plain(from + wide + 6., false, rest, ink);
    whole
}
