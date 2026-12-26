//! The marks that make a style: its folder, its choice, its gauge and its
//! figures.
use super::{line, Skin};
use crate::{shown::Ground, Rect, Spot};
use platform_win::listing::{Home, Listing, Place, ALWAYS, AWAY};
use render::{
    mix, Canvas, Glyph, Image, InterfaceStyle, Line, Palette, Path, RingGauge, Tone, INK, TABULAR,
    WHITE,
};
use std::sync::Arc;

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
/// How far one has scrolled. A contrast theme has no faint lines.
pub fn thumb(c: &Canvas, at: Rect, near: bool) {
    let (w, a) = match (near, c.theme()) {
        (true, Some(_)) => (6., 1.),
        (false, Some(_)) => (3., 1.),
        (true, _) => (6., 0.5),
        _ => (3., 0.2),
    };
    c.fill(at.right() - w, at.y, w, at.h, w / 2., WHITE, a)
}
/// Where the keyboard is.
pub fn ring(c: &Canvas, s: &Skin, at: Rect) {
    let r = c.pill(at.h);
    // A theme turns this ink into its own for words.
    let (hue, a) = match c.theme() {
        Some(_) => (WHITE, 1.),
        None if s.body.light => (s.halo_edge(), 1.),
        None => (s.edge(0.35), 0.95),
    };
    let at = at.grown(-1.);
    if s.body.light && c.theme().is_none() {
        // As around what has the keyboard on the Dock: over a dark desktop a
        // pale glass is grey, and this line stands out from any of it.
        c.inked(false, || {
            c.ring(at.x, at.y, at.w, at.h, r, 0xffffff, 0.9, 4.)
        })
    }
    c.ring(at.x, at.y, at.w, at.h, r, hue, a, 2.)
}
/// The keyboard's place among the rows, where the row is not the only one
/// chosen.
pub fn cursor(c: &Canvas, s: &Skin, at: Rect, active: bool) {
    let r = corner(c, s, at.h);
    let hue = c.theme().map_or(s.edge(0.), |_| WHITE);
    let a = if active { 1. } else { 0.45 };
    if s.is(InterfaceStyle::Dither) || c.theme().is_some() {
        // Dashes on whole pixels.
        let at = Rect::new(c.snap(at.x), c.snap(at.y), at.w, at.h);
        c.dashed(at.x + 1., at.y + 1., at.w - 2., at.h - 2., r, hue, a, 0.)
    } else {
        c.ring(at.x + 0.5, at.y + 0.5, at.w - 1., at.h - 1., r, hue, a, 1.)
    }
}
/// How much ink is in a chosen row of the two flat styles. It stands out from
/// the list as the chosen row of Search does in the same style.
pub(super) fn tint(s: &Skin) -> f32 {
    if s.body.light {
        0.13
    } else {
        0.135
    }
}
/// What a run of chosen rows lies on. They are `row` high, and `words` is how
/// far in their names begin. `light` is where the pointer is, for the lens
/// that has light in it.
pub fn chosen(
    c: &Canvas,
    s: &Skin,
    at: Rect,
    (row, words): (f32, f32),
    light: Option<(f32, f32)>,
    active: bool,
) {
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
            c.fill(at.x, at.y, at.w, at.h, 0., WHITE, tint(s) * strength);
            let rows = (at.h / row).round() as usize;
            for i in 0..rows {
                let at = Rect::new(at.x, at.y + i as f32 * row, words, row);
                printed_edge(c, s, at, active)
            }
        }
        InterfaceStyle::Focus => c.fill(at.x, at.y, at.w, at.h, r, WHITE, tint(s) * strength),
    }
    if s.body.contrast {
        c.ring(at.x, at.y, at.w, at.h, r, WHITE, 0.6, c.px)
    }
}
/// A column of dots at the left edge of a row, and the print that fades from
/// it into the flat fill. It ends where the name begins: nothing lies behind
/// words.
fn printed_edge(c: &Canvas, s: &Skin, at: Rect, active: bool) {
    let (wide, row) = (at.w, at.h);
    let hue = if active { s.hue } else { s.quiet() };
    let k = key(1, hue, row as u32 | (s.body.pattern as u32) << 8);
    c.stamp(k, (at.x, at.y), (wide, row), |c| {
        // Cells that meet the next row's without a seam.
        let pitch = row / (row / 4.).round();
        let cell = c.grid(pitch);
        let size = ((wide / cell) as usize, (row / cell).round() as usize);
        // The edge is full. What follows is faint, and its dots drop out one
        // by one on their way.
        let light = |i: usize, j: usize| {
            if i == 0 {
                return 1.;
            }
            let far = i as f32 / size.0 as f32;
            let tone = 0.34 * (1. - far).powf(1.6);
            if tone < bayer(i, j) * 0.3 {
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
        // A print is not turned round on a pale sheet as other ink is.
        let ink = if s.body.light {
            render::flip(s.quiet())
        } else {
            s.quiet()
        };
        c.print(0., 0., size, pitch, 1., |i, j| {
            // It thins out upward, dot by dot.
            let up = (j as f32 + 0.5) / rows as f32;
            if up * 1.1 < bayer(i, j) {
                return Tone::NONE;
            }
            Tone::new(0.05 + 0.07 * up, ink)
        })
    })
}
/// An icon of Windows', in its own colours.
pub fn icon(c: &Canvas, icon: &Arc<Image>, at: (f32, f32), size: f32, alpha: f32) {
    let pale = c.is_pale();
    let _own = c.own_colours();
    if pale && is_white(icon) {
        // Made for a dark taskbar. It gets one to stand on.
        c.fill(at.0, at.1, size, size, 4., 0x3a3a44, alpha)
    }
    c.fade(alpha, || c.put(icon, at))
}
/// The arrow over the icon of a shortcut, at its foot on the left. It is drawn
/// once for each size and kept.
pub fn arrow(c: &Canvas, (x, y): (f32, f32), size: f32, alpha: f32) {
    const PAPER: u32 = 0xf6f8fc;
    const BLUE: u32 = 0x1450b8;
    let edge = c.snap((size * 0.4).clamp(9., 28.));
    let _own = c.own_colours();
    c.fade(alpha, || {
        let at = (x, y + size - edge);
        c.stamp(key(8, 0, 0), at, (edge, edge), |c| {
            let to = |v: f32| v * edge;
            let wide = to(0.13).max(1.2);
            let line = |a: (f32, f32), b: (f32, f32)| {
                c.line(to(a.0), to(a.1), to(b.0), to(b.1), wide, BLUE, 1.)
            };
            c.fill(0., 0., edge, edge, to(0.2), PAPER, 1.);
            c.ring(0., 0., edge, edge, to(0.2), BLUE, 0.35, c.px);
            line((0.26, 0.74), (0.7, 0.3));
            line((0.36, 0.27), (0.76, 0.27));
            line((0.73, 0.25), (0.73, 0.64))
        })
    })
}
/// A picture of a file, with a line around it where it would run into the
/// sheet, and something to stand on where it could not be seen.
pub fn picture(c: &Canvas, s: &Skin, (image, ground): (&Arc<Image>, Ground), at: Rect, alpha: f32) {
    let pale = c.is_pale();
    let radius = match s.body.style {
        InterfaceStyle::Dither => 0.,
        InterfaceStyle::Focus => 2.,
        InterfaceStyle::Sable => (at.w.min(at.h) * 0.1).min(6.),
    };
    let ink = if pale { 0 } else { WHITE };
    c.fade(alpha, || {
        let _own = c.own_colours();
        let plate = match ground {
            Ground::UnderDark if !pale => Some(0xe4e4ea),
            Ground::UnderLight if pale => Some(0x3a3a44),
            _ => None,
        };
        if let Some(plate) = plate {
            c.fill(at.x, at.y, at.w, at.h, radius, plate, 1.)
        }
        if ground == Ground::Covered {
            c.framed_image_arc(image, (at.x, at.y, at.w, at.h), radius, ink, 0.14)
        } else {
            c.image_arc(image, at.x, at.y, at.w, at.h)
        }
    })
}
/// What a file is, beside a name that hides it. `at` is its left end and the
/// middle of its height.
pub fn ending(c: &Canvas, tag: &str, (x, y): (f32, f32), w: f32, h: f32) {
    const AMBER: u32 = 0xf0a020;
    c.ring(x, y - h / 2., w, h, 4., AMBER, 0.8, 1.);
    c.line_of(Line {
        x: x + 6.,
        y,
        ink: AMBER,
        ..crate::tile::tag_line(tag)
    });
}
/// The mark of a place that is no folder.
pub fn of_place(place: Place) -> Glyph {
    match place {
        Place::Home => Glyph::House,
        Place::Pc => Glyph::Chip,
        Place::Bin => Glyph::Trash,
    }
}
/// The mark of a folder everyone has.
pub fn of_home(home: Option<Home>) -> Glyph {
    match home {
        Some(Home::Desktop) => Glyph::Display,
        Some(Home::Downloads) => Glyph::Download,
        Some(Home::Documents) => Glyph::File,
        Some(Home::Pictures) => Glyph::Image,
        Some(Home::Music) => Glyph::Music,
        Some(Home::Videos) => Glyph::Film,
        Some(Home::Profile) | None => Glyph::Folder,
    }
}
/// What a cloud's program has said of a file: that it is online only, on
/// this PC as well, or here for good. The last is the first one filled.
pub fn cloud(c: &Canvas, s: &Skin, list: &Listing, i: usize, (x, y): (f32, f32), ink: u32) {
    const SIZE: f32 = 14.;
    if list.is(i, AWAY) {
        return c.glyph_stamp(Glyph::Cloud, x, y, SIZE, ink);
    }
    if !list.is(i, ALWAYS) {
        return c.glyph_stamp(Glyph::Check, x, y, SIZE, ink);
    }
    let square = s.is(InterfaceStyle::Dither) || c.theme().is_some();
    let r = if square { 2. } else { SIZE / 2. };
    c.fill(x, y, SIZE, SIZE, r, ink, 0.9);
    let hole = s.sheet.base;
    let _own = c.pale_scope(false);
    c.glyph_stamp(Glyph::Check, x + 2., y + 2., SIZE - 4., hole)
}
/// An icon with nothing in it that shows on a pale sheet. Most are known by
/// their first pixels not to be one.
fn is_white(icon: &Image) -> bool {
    let (pixels, _) = icon.pixels.as_chunks::<4>();
    let mut solid = pixels.iter().filter(|p| p[3] > 160);
    solid.all(|p| p[..3].iter().all(|c| *c as u32 * 255 > 215 * p[3] as u32))
}
/// The folder of the style, `size` high and wide.
pub fn folder(c: &Canvas, s: &Skin, x: f32, y: f32, size: f32, alpha: f32) {
    if c.theme().is_some() {
        return c.glyph_stamp(Glyph::Folder, x, y, size, WHITE);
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
/// The order in which the cells of a 4 × 4 tile light up, nought to one.
fn bayer(i: usize, j: usize) -> f32 {
    const ORDER: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
    (ORDER[j % 4][i % 4] as f32 + 0.5) / 16.
}
/// A folder in one hue and two inks. Its light falls off downward and is
/// dithered, a pixel at a time, as pictures were once printed.
fn dotted_folder(c: &Canvas, size: f32, hue: u32) {
    // The larger it is drawn, the coarser its grain, so the grain is seen.
    let cell = (size / c.px / 16.).round().max(1.) * c.px;
    let n = (size / cell) as usize;
    let at = |v: f32| (v * n as f32 / 16.).round() as usize;
    let (left, right, top, foot) = (at(1.), at(15.), at(2.), at(14.));
    let (lid, tab) = (at(5.), at(7.));
    let face = lid + at(1.);
    c.inked(false, || {
        for j in top..foot {
            for i in left..right {
                let corner = (i == left || i == right - 1) && (j == foot - 1 || j == top);
                let above = j < lid - at(1.) && i >= tab;
                if corner || above {
                    continue;
                }
                let (n, a) = if j < face {
                    // The back of it, with the tab.
                    (hue, if j == top { 0.95 } else { 0.5 })
                } else if j == face {
                    (mix(hue, WHITE, 0.45), 1.)
                } else {
                    let down = (j - face) as f32 / (foot - face) as f32;
                    let lit = 0.92 - 0.8 * down > bayer(i, j);
                    (hue, if lit { 0.95 } else { 0.34 })
                };
                c.fill(i as f32 * cell, j as f32 * cell, cell, cell, 0., n, a)
            }
        }
    })
}
/// The raised sheet of Sable: near enough to solid to read on, with a thin
/// edge of light and no more of a rim than that.
pub fn paper(c: &Canvas, p: Palette, at: Rect, depth: f32) {
    const R: f32 = 10.;
    let (x, y, w, h) = (at.x, at.y, at.w, at.h);
    let cast = || c.shadow(x, y, w, h, R, depth);
    if c.theme().is_none() && p.light && p.alpha < 1. {
        // Only beside it: through a pale sheet its own shadow is seen, and
        // makes it grey.
        const PAST: f32 = 24.;
        c.clip(x - PAST, y - PAST, w + 2. * PAST, PAST, cast);
        c.clip(x - PAST, y + h, w + 2. * PAST, PAST, cast);
        c.clip(x - PAST, y, PAST, h, cast);
        c.clip(x + w, y, PAST, h, cast)
    } else if c.theme().is_none() {
        cast()
    }
    c.inked(false, || {
        let sheet = [(0., p.raised, p.alpha), (1., p.base, p.alpha)];
        c.linear(x, y, w, h, R, false, &sheet);
        if c.theme().is_some() || p.contrast {
            return;
        }
        let edge = if p.light {
            [
                (0., 0xffffff, 0.95),
                (0.2, 0xffffff, 0.7),
                (1., 0xffffff, 0.5),
            ]
        } else {
            [
                (0., 0xffffff, 0.22),
                (0.12, 0xffffff, 0.09),
                (1., 0xffffff, 0.05),
            ]
        };
        c.ring_linear(x, y, w, h, R, &edge, 1., c.px)
    });
    if c.theme().is_some() || p.contrast {
        c.ring(x, y, w, h, R, WHITE, 0.5, c.px)
    }
}
/// A window with a line in it, and one side of the line filled or not: the
/// left one, or the right one where `part` is below nought.
pub fn window(c: &Canvas, x: f32, y: f32, part: f32, on: bool, ink: u32) {
    let (right, part) = (part < 0., part.abs());
    let which = u32::from(on) << 8 | u32::from(right) << 9;
    let k = key(5, ink, (part * 100.) as u32 | which);
    c.stamp(k, (x, y), (16., 16.), |c| {
        let px = c.px;
        let line = (1.2 / px).round() * px;
        let (l, t, w, h) = (
            px * (1. / px).round(),
            c.snap(2.5),
            c.snap(14.),
            c.snap(11.),
        );
        c.ring(l, t, w, h, 2.5, ink, 1., line);
        let at = c.snap(l + (w - line) * part);
        if on {
            let (from, to) = if right {
                (at + line, l + w - line)
            } else {
                (l + line, at)
            };
            c.fill(from, t + line, to - from, h - 2. * line, 1., ink, 0.32)
        }
        c.fill(at, t + line, line, h - 2. * line, 0., ink, 1.)
    })
}
/// How a folder is looked at: in rows, or as a grid of pictures.
pub fn look(c: &Canvas, x: f32, y: f32, rows: bool, ink: u32) {
    c.stamp(key(7, ink, u32::from(rows)), (x, y), (16., 16.), |c| {
        let line = (1.2 / c.px).round() * c.px;
        if rows {
            for y in [3.5, 7.5, 11.5] {
                let y = c.snap(y);
                c.fill(c.snap(1.5), y, c.snap(2.), line, 0., ink, 1.);
                c.fill(c.snap(5.5), y, c.snap(9.), line, 0., ink, 1.)
            }
            return;
        }
        let side = c.snap(5.5);
        for (x, y) in [(2., 2.), (8.5, 2.), (2., 8.5), (8.5, 8.5)] {
            c.ring(c.snap(x), c.snap(y), side, side, 1.2, ink, 1., line)
        }
    })
}
/// The mark on one of the window's own buttons, round a point.
pub fn caption(c: &Canvas, spot: Spot, maximized: bool, (x, y): (f32, f32), ink: u32) {
    let k = key(
        6,
        ink,
        match spot {
            Spot::Least => 0,
            Spot::Most if maximized => 1,
            Spot::Most => 2,
            _ => 3,
        },
    );
    let k1 = c.px;
    let half = (5. / k1).round() * k1;
    let edge = half + 2. * k1;
    c.stamp(k, (x - edge, y - edge), (2. * edge, 2. * edge), |c| {
        let (from, to, k) = (2. * k1, edge + half, k1);
        let line = |x0, y0, x1, y1| c.line(x0, y0, x1, y1, k, ink, 1.);
        match spot {
            Spot::Least => c.fill(from, edge, 2. * half, k, 0., ink, 1.),
            Spot::Most if maximized => {
                let two = 2. * (1. / k).round() * k;
                let side = 2. * half - two;
                c.ring(from, from + two, side, side, 1., ink, 1., k);
                line(from + two, from + k / 2., to, from + k / 2.);
                line(to - k / 2., from, to - k / 2., to - two)
            }
            Spot::Most => c.ring(from, from, 2. * half, 2. * half, 1., ink, 1., k),
            _ => {
                line(from, from, to, to);
                line(to, from, from, to)
            }
        }
    })
}
/// How full a drive is. It says so in the style's own way.
pub fn gauge(c: &Canvas, s: &Skin, at: Rect, used: f32) {
    let full = used > 0.9;
    let hue = if full { 0xf0a020 } else { s.hue };
    match s.body.style {
        InterfaceStyle::Sable => {
            // The light around it needs some room. Made anew for every
            // picture it would hold up the processor for a whole one.
            const ROOM: f32 = 6.;
            let b = s.body;
            let kind = u32::from(b.light) | u32::from(b.glass) << 1 | u32::from(b.contrast) << 2;
            // Finer steps than these cannot be seen in a ring this small.
            let used = (used * 500.).round();
            let k = key(6, hue, used as u32 | kind << 10);
            let half = at.h / 2. + ROOM;
            let corner = (at.x + at.w / 2. - half, at.mid() - half);
            c.stamp(k, corner, (2. * half, 2. * half), |c| {
                let ring = RingGauge {
                    x: half,
                    y: half,
                    r: at.h / 2. - 2.,
                    width: (at.h / 8.).max(2.5),
                    value: used / 500.,
                    done: 0.,
                };
                c.ring_gauge(ring, None, hue, b)
            })
        }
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
            // On whole pixels, so its ends are as sharp as its sides.
            let (x, y, h) = (c.snap(at.x), c.snap(at.mid() - 1.), c.snap(2.));
            let part = c.snap((at.w * used).max(2.));
            c.fill(x, y, c.snap(at.w), h, 0., WHITE, 0.14);
            let ink = if full { hue } else { s.quiet() };
            c.fill(x, y, part, h, 0., ink, 1.)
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
    const HIGH: f32 = 10.;
    let n = text.find(|c: char| !c.is_ascii_digit()).unwrap_or(0);
    // A figure with a part behind a point has no form in points.
    let whole = n > 0 && !text[n..].starts_with(['.', ',']);
    // Points come in whole pixels. Where that makes them taller than the
    // words beside them, they would reach into the last row.
    let high = c.matrix_height(HIGH);
    let fit = c.points_fit(HIGH) && high < HIGH + 1.;
    if !whole || !s.is(InterfaceStyle::Dither) || !fit || c.theme().is_some() {
        return plain(x, right, text, ink);
    }
    let (count, rest) = text.split_at(n);
    let wide = c.matrix_width(count, HIGH);
    let rest = rest.trim_start();
    let after = c.renderer().line_width(rest, 12., TABULAR);
    const GAP: f32 = 4.;
    // The words of 12 units stand this far below their middle, and the
    // points stand on the same line.
    const FEET: f32 = 4.3;
    let all = wide + GAP + after;
    let from = if right { x - all } else { x };
    c.matrix_text(count, from, c.snap(y + FEET) - high, HIGH, WHITE, None);
    plain(from + wide + GAP, false, rest, ink);
    all
}
