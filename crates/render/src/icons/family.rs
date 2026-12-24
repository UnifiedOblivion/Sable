//! The general glyphs, drawn as one family on a 24-unit grid.
//!
//! Every mark follows the same rules. Strokes are 1.5 px at 20 px, with round
//! ends and joins. Marks keep to an 18-unit live area, and corners share a
//! small set of radii. The main body carries a breath of tone, and one part
//! of each mark is solid: a knob, a label, a cursor. That detail tells a
//! mark apart at 16 px, where outlines alone look alike. A mark whose detail
//! does not survive that size has a second drawing for it. See `small`.
//!
//! `fit` sets every size on whole pixels, so the numbers here are where a
//! line belongs and not where one pixel ends. Things that repeat are one
//! part, and keep an even step at every size.
use super::Glyph;
use crate::Path::{self, *};

pub(super) enum Part {
    /// A rounded box with tone: x, y, width, height, radius.
    Pane(f32, f32, f32, f32, f32),
    /// An ellipse, with tone when asked for: centre, radii.
    Oval(f32, f32, f32, f32, bool),
    /// A closed figure with softened corners and tone.
    Body(&'static [(f32, f32)], f32),
    /// An open run with softened corners.
    Run(&'static [(f32, f32)], f32),
    /// Part of a circle: centre, radius, from and to in degrees clockwise
    /// from the top.
    Arc(f32, f32, f32, f32, f32),
    /// A drawn figure. A closed one carries tone.
    Drawn(f32, f32, &'static [Path], bool),
    /// Solid parts. The first is a drawn figure.
    Full(f32, f32, &'static [Path]),
    Dot(f32, f32, f32),
    Block(f32, f32, f32, f32, f32),
    Solid(&'static [(f32, f32)], f32),
    Star(f32, f32, f32),
    /// Solid bars standing in a row: the middle of the row, the step from
    /// one to the next, their width and the height of each.
    Comb(f32, f32, f32, f32, &'static [f32]),
    /// Solid dots on a grid: its middle, the steps across and down, their
    /// radius, how many to a row, and a row of bits for each row.
    Points(f32, f32, f32, f32, f32, usize, &'static [u8]),
    /// Square cells three to a row, filled where a bit is set and hollow
    /// where not: the middle, the step, and the side of a cell.
    Mesh(f32, f32, f32, f32, &'static [u8; 3]),
}
use Part::*;

/// Points of a figure with each corner eased by `r`, or by half of its
/// shorter side where there is no room for that.
/// Returns where the figure starts.
pub(super) fn soften(
    points: &[(f32, f32)],
    r: f32,
    closed: bool,
    mut step: impl FnMut(Path),
) -> (f32, f32) {
    let n = points.len();
    let toward = |a: (f32, f32), b: (f32, f32), room: f32| {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let d = dx.hypot(dy).max(0.001);
        let t = (r / d).min(room);
        (a.0 + dx * t, a.1 + dy * t)
    };
    let start = if closed {
        toward(points[0], points[1], 0.5)
    } else {
        points[0]
    };
    let turns = if closed { 1..n + 1 } else { 1..n - 1 };
    for i in turns {
        let (before, at, after) = (points[i - 1], points[i % n], points[(i + 1) % n]);
        // An end of an open run gives its whole length to the corner.
        let first = if !closed && i == 1 { 0.96 } else { 0.5 };
        let last = if !closed && i + 2 == n { 0.96 } else { 0.5 };
        let (from, to) = (toward(at, before, first), toward(at, after, last));
        let pull = |p: (f32, f32)| (p.0 + (at.0 - p.0) * 0.56, p.1 + (at.1 - p.1) * 0.56);
        let (a, b) = (pull(from), pull(to));
        step(Line(from.0, from.1));
        step(Curve(a.0, a.1, b.0, b.1, to.0, to.1));
    }
    if !closed {
        step(Line(points[n - 1].0, points[n - 1].1))
    }
    start
}
/// A circular arc as curves of a quarter turn or less, a step at a time.
/// Returns where it starts.
pub(super) fn arc(
    (cx, cy, r): (f32, f32, f32),
    from: f32,
    to: f32,
    mut step: impl FnMut(Path),
) -> (f32, f32) {
    let steps = ((to - from) / 90.).ceil().max(1.);
    let turn = ((to - from) / steps).to_radians();
    let k = 4. / 3. * (turn / 4.).tan() * r;
    let at = |a: f32| (cx + r * a.sin(), cy - r * a.cos());
    let first = from.to_radians();
    for i in 0..steps as usize {
        let (a, b) = (first + turn * i as f32, first + turn * (i + 1) as f32);
        let (p, q) = (at(a), at(b));
        step(Curve(
            p.0 + k * a.cos(),
            p.1 + k * a.sin(),
            q.0 - k * b.cos(),
            q.1 - k * b.sin(),
            q.0,
            q.1,
        ))
    }
    at(first)
}
/// A four-point star with drawn-in sides.
pub(super) fn star(x: f32, y: f32, r: f32) -> ((f32, f32), [Path; 4]) {
    let (n, k) = (r * 0.12, r * 0.34);
    (
        (x, y - r),
        [
            Curve(x + n, y - k, x + k, y - n, x + r, y),
            Curve(x + k, y + n, x + n, y + k, x, y + r),
            Curve(x - n, y + k, x - k, y + n, x - r, y),
            Curve(x - k, y - n, x - n, y - k, x, y - r),
        ],
    )
}
const FRAME: [Part; 4] = [
    Run(&[(3.4, 8.2), (3.4, 3.4), (8.2, 3.4)], 3.),
    Run(&[(15.8, 3.4), (20.6, 3.4), (20.6, 8.2)], 3.),
    Run(&[(20.6, 15.8), (20.6, 20.6), (15.8, 20.6)], 3.),
    Run(&[(8.2, 20.6), (3.4, 20.6), (3.4, 15.8)], 3.),
];
const CRESCENT: Part = Drawn(
    10.6,
    3.2,
    &[
        Curve(6.3, 3.9, 3.1, 7.5, 3.1, 12.),
        Curve(3.1, 16.9, 7.1, 20.9, 12., 20.9),
        Curve(16.4, 20.9, 20.1, 17.7, 20.8, 13.5),
        Curve(15.4, 16.6, 7.6, 9.4, 10.6, 3.2),
    ],
    true,
);
const SPEAKER: Part = Body(
    &[
        (3.4, 9.2),
        (6.9, 9.2),
        (11.6, 5.2),
        (11.6, 18.8),
        (6.9, 14.8),
        (3.4, 14.8),
    ],
    1.5,
);
const SCREEN: Part = Pane(2.8, 3.8, 18.4, 12.8, 2.8);
const STEM: Part = Run(&[(12., 16.6), (12., 20.4)], 0.);
const FOOT: Part = Run(&[(8.6, 20.4), (15.4, 20.4)], 0.);
const LENS: Part = Body(
    &[(15.8, 10.8), (21.4, 7.4), (21.4, 16.6), (15.8, 13.2)],
    1.2,
);
const CONSOLE: Part = Pane(2.6, 4., 18.8, 16., 3.);
const CLOUD: Part = Drawn(
    6.8,
    18.8,
    &[
        Line(17.4, 18.8),
        Curve(19.7, 18.8, 21.5, 17., 21.5, 14.7),
        Curve(21.5, 12.5, 19.8, 10.7, 17.6, 10.6),
        Curve(17., 7.4, 14.6, 5.2, 11.6, 5.2),
        Curve(8.5, 5.2, 5.9, 7.6, 5.7, 10.8),
        Curve(3.9, 11.3, 2.5, 12.9, 2.5, 14.8),
        Curve(2.5, 17., 4.4, 18.8, 6.8, 18.8),
    ],
    true,
);
const PROMPT: Part = Run(&[(6.8, 9.), (9.8, 12.), (6.8, 15.)], 0.6);

const SLASH: Part = Run(&[(4., 4.), (20., 20.)], 0.);
const DISPLAY_PANE: Part = Pane(3., 3., 18., 18., 3.8);
const PAGE: Part = Body(
    &[(5., 2.8), (13.4, 2.8), (19., 8.4), (19., 21.2), (5., 21.2)],
    2.4,
);
const SHUTTER_KEY: Part = Dot(12., 12., 3.5);
const TIMER_CASE: Part = Oval(12., 13.6, 7.6, 7.6, true);
const TIMER_CROWN: Part = Run(&[(9.4, 2.8), (14.6, 2.8)], 0.);
const TIMER_STEM: Part = Run(&[(12., 2.8), (12., 6.)], 0.);
const TIMER_HAND: Part = Run(&[(12., 13.6), (15., 10.4)], 0.);
const LOCK_BODY: Part = Pane(4.8, 10.4, 14.4, 10.6, 3.);
const LOCK_HOLE: Part = Run(&[(12., 14.4), (12., 17.)], 0.);
/// Whether a mark `size` pixels wide is drawn from the small set.
pub(super) fn is_small(g: Glyph, size: f32) -> bool {
    size < match g {
        Glyph::ViewChange => 26.,
        Glyph::Weather | Glyph::Sphere => 23.,
        Glyph::Calendar | Glyph::Reader => 19.5,
        _ => 17.5,
    }
}
/// The mark whose lines this one keeps to. Two states of one thing stand on
/// the same pixels, so what they share does not jump when one replaces the
/// other.
pub(super) fn basis(g: Glyph) -> Glyph {
    match g {
        Glyph::Unlock => Glyph::Lock,
        Glyph::MicOff => Glyph::Mic,
        Glyph::BellOff => Glyph::Bell,
        Glyph::Hide => Glyph::Eye,
        Glyph::CloudOff => Glyph::Cloud,
        Glyph::DisplayOff => Glyph::Display,
        Glyph::Mute | Glyph::VolumeLow => Glyph::Volume,
        _ => g,
    }
}
/// The parts of a mark, back to front, for one shown `size` pixels wide. The
/// box each one is drawn in is the 24-unit grid, so the size a caller gives
/// includes the clear margin.
pub(super) fn parts(g: Glyph, size: f32) -> (&'static [Part], &'static [Part]) {
    let own = small(g)
        .filter(|_| is_small(g, size))
        .unwrap_or_else(|| large(g));
    let frame: &'static [Part] = if matches!(g, Glyph::Camera | Glyph::TextScan) {
        &FRAME
    } else {
        &[]
    };
    (frame, own)
}
/// The marks whose detail does not survive 16 pixels, drawn again with less
/// of it. The silhouette is the same.
fn small(g: Glyph) -> Option<&'static [Part]> {
    use Glyph::*;
    Some(match g {
        Mic => &[
            Pane(8.5, 2.7, 7., 11.4, 3.5),
            Arc(12., 11., 7., 98., 262.),
            Run(&[(12., 18.), (12., 21.2)], 0.),
        ],
        Display => &[SCREEN, STEM, FOOT],
        Keyboard => &[
            Pane(2.4, 5.4, 19.2, 13.2, 3.),
            Points(12., 10., 4.5, 1., 0.9, 3, &[7]),
            Run(&[(8.2, 14.7), (15.8, 14.7)], 0.),
        ],
        File => &[PAGE, Run(&[(8.6, 15.4), (15.4, 15.4)], 0.)],
        Agents => &[
            CONSOLE,
            Run(&[(7.4, 9.), (10.4, 12.), (7.4, 15.)], 0.6),
            Dot(15.6, 12., 2.4),
        ],
        Memory => &[
            Body(
                &[
                    (5.4, 3.),
                    (18.6, 3.),
                    (18.6, 21.2),
                    (12., 16.6),
                    (5.4, 21.2),
                ],
                2.,
            ),
            Run(&[(9.6, 8.4), (14.4, 8.4)], 0.),
        ],
        Memo => &[
            Body(
                &[
                    (3.8, 3.4),
                    (20.2, 3.4),
                    (20.2, 14.4),
                    (14., 20.6),
                    (3.8, 20.6),
                ],
                2.6,
            ),
            Run(&[(14., 20.), (14., 14.4), (19.6, 14.4)], 1.6),
            Run(&[(8., 9.), (15.8, 9.)], 0.),
        ],
        Shelf => &[
            Pane(4., 9.4, 5.6, 8., 1.8),
            Pane(12.4, 3.6, 7.6, 13.8, 2.2),
            Run(&[(2.8, 20.8), (21.2, 20.8)], 0.),
        ],
        Window => &[CONSOLE, Run(&[(2.6, 9.2), (21.4, 9.2)], 0.)],
        Drive => &[
            Run(&[(3.4, 13.6), (6.4, 4.2), (17.6, 4.2), (20.6, 13.6)], 2.4),
            Pane(2.8, 12.8, 18.4, 7.4, 2.6),
            Dot(16.4, 16.5, 1.3),
        ],
        // At this size a flat curve keeps to its column of pixels.
        Volume => &[
            SPEAKER,
            Arc(6.4, 12., 10., 64., 116.),
            Arc(6.4, 12., 14.4, 60., 120.),
        ],
        VolumeLow => &[SPEAKER, Arc(6.4, 12., 10., 64., 116.)],
        Reply => &[
            Body(
                &[
                    (3., 4.2),
                    (21., 4.2),
                    (21., 17.2),
                    (11.8, 17.2),
                    (7.2, 21.),
                    (7.2, 17.2),
                    (3., 17.2),
                ],
                3.2,
            ),
            Points(12., 10.7, 4.5, 1., 1.2, 3, &[7]),
        ],
        Bell => &[BELL, Block(10., 19.6, 4., 1.8, 0.9)],
        BellOff => &[
            Drawn(
                6.4,
                9.4,
                &[Curve(6.4, 13., 6.8, 14.4, 5.1, 16.4), Line(14., 16.4)],
                false,
            ),
            Drawn(
                8.9,
                4.5,
                &[
                    Curve(9.8, 3.9, 10.9, 3.6, 12., 3.6),
                    Curve(15.1, 3.6, 17.6, 6., 17.6, 9.6),
                    Curve(17.6, 11.6, 17.6, 12.9, 18., 14.2),
                ],
                false,
            ),
            Block(10., 19.6, 4., 1.8, 0.9),
            SLASH,
        ],
        ViewChange => &[
            Block(2.8, 3.2, 10.2, 7.2, 2.4),
            Pane(8.6, 12.6, 12.2, 8., 2.6),
        ],
        // What is left of the sun above the cloud, with a gap between them.
        Weather => &[
            Solid(
                &[
                    (12.6, 7.4),
                    (12.2, 4.4),
                    (9.2, 2.6),
                    (6., 2.8),
                    (3.4, 5.2),
                    (3., 8.6),
                    (5., 11.6),
                    (6.6, 10.8),
                    (8.8, 8.2),
                ],
                2.,
            ),
            WEATHER_CLOUD,
        ],
        Sphere => &[Points(
            12.,
            12.,
            4.6,
            4.6,
            1.4,
            4,
            &[0b0110, 0b1111, 0b1111, 0b0110],
        )],
        Sparkles | Mark => &[Star(10.2, 13., 8.8), Star(18.6, 5.8, 4.2)],
        Hub => &[
            Pane(2.2, 6.4, 19.6, 11.2, 5.6),
            Dot(8.2, 12., 2.4),
            Run(&[(13., 12.), (17., 12.)], 0.),
        ],
        CloudOff => &[
            Drawn(
                4.9,
                10.9,
                &[
                    Curve(3.5, 11.6, 2.5, 13.1, 2.5, 14.8),
                    Curve(2.5, 17., 4.4, 18.8, 6.8, 18.8),
                    Line(16., 18.8),
                ],
                false,
            ),
            Drawn(
                9.4,
                5.7,
                &[
                    Curve(10.1, 5.4, 10.8, 5.2, 11.6, 5.2),
                    Curve(14.6, 5.2, 17., 7.4, 17.6, 10.6),
                    Curve(19.8, 10.7, 21.5, 12.5, 21.5, 14.7),
                    Curve(21.5, 15.6, 21.2, 16.4, 20.8, 17.1),
                ],
                false,
            ),
            SLASH,
        ],
        Degrees => &[
            Drawn(
                9.4,
                13.8,
                &[
                    Line(9.4, 5.4),
                    Curve(9.4, 3.96, 10.56, 2.8, 12., 2.8),
                    Curve(13.44, 2.8, 14.6, 3.96, 14.6, 5.4),
                    Line(14.6, 13.8),
                    Curve(15.9, 14.6, 16.6, 15.8, 16.6, 17.),
                    Curve(16.6, 19.4, 14.5, 21.3, 12., 21.3),
                    Curve(9.5, 21.3, 7.4, 19.4, 7.4, 17.),
                    Curve(7.4, 15.8, 8.1, 14.6, 9.4, 13.8),
                ],
                true,
            ),
            Dot(12., 17., 2.2),
        ],
        Lock => &[LOCK_SHACKLE, LOCK_BODY, Dot(12., 15.7, 1.6)],
        Unlock => &[OPEN_SHACKLE, LOCK_BODY, Dot(12., 15.7, 1.6)],
        Calendar => &[
            Pane(3.4, 4.6, 17.2, 16., 3.),
            Run(&[(3.4, 9.6), (20.6, 9.6)], 0.),
            Comb(12., 3.8, 8., 1.8, &[3.4, 3.4]),
            Block(12.8, 13., 4.2, 4.2, 1.),
        ],
        Reader => &[
            Pane(2.8, 4., 10.4, 16., 2.8),
            Arc(6.4, 12., 10.4, 64., 116.),
            Arc(6.4, 12., 14.6, 60., 120.),
        ],
        _ => return None,
    })
}
const WEATHER_CLOUD: Part = Drawn(
    9.9,
    20.4,
    &[
        Line(18.2, 20.4),
        Curve(20.1, 20.4, 21.5, 19.1, 21.5, 17.3),
        Curve(21.5, 15.7, 20.2, 14.3, 18.5, 14.2),
        Curve(18., 11.8, 16.1, 10.2, 13.8, 10.2),
        Curve(11.3, 10.2, 9.3, 12., 9.1, 14.4),
        Curve(7.6, 14.8, 6.6, 15.9, 6.6, 17.3),
        Curve(6.6, 19., 8., 20.4, 9.9, 20.4),
    ],
    true,
);
const BELL: Part = Drawn(
    5.1,
    16.6,
    &[
        Curve(6.6, 14.6, 6.4, 13., 6.4, 9.4),
        Curve(6.4, 6., 8.8, 3.4, 12., 3.4),
        Curve(15.2, 3.4, 17.6, 6., 17.6, 9.4),
        Curve(17.6, 13., 17.4, 14.6, 18.9, 16.6),
        Line(5.1, 16.6),
    ],
    true,
);
const CLAPPER: Part = Drawn(10., 19.9, &[Curve(11., 21.3, 13., 21.3, 14., 19.9)], false);
const LOCK_SHACKLE: Part = Drawn(
    8.,
    10.4,
    &[
        Line(8., 7.),
        Curve(8., 4.8, 9.8, 3., 12., 3.),
        Curve(14.2, 3., 16., 4.8, 16., 7.),
        Line(16., 10.4),
    ],
    false,
);
const OPEN_SHACKLE: Part = Drawn(
    8.,
    10.4,
    &[
        Line(8., 7.),
        Curve(8., 4.8, 9.8, 3., 12., 3.),
        Curve(13.8, 3., 15.3, 4.1, 15.8, 5.7),
    ],
    false,
);
fn large(g: Glyph) -> &'static [Part] {
    use Glyph::*;
    match g {
        // Six rounded teeth, wide enough to stay teeth at 16 px.
        Gear => &[
            Body(
                &[
                    (10., 2.7),
                    (14., 2.7),
                    (14.6, 5.5),
                    (16.3, 6.5),
                    (19.05, 5.6),
                    (21.05, 9.1),
                    (18.95, 11.),
                    (18.95, 13.),
                    (21.05, 14.9),
                    (19.05, 18.4),
                    (16.3, 17.5),
                    (14.6, 18.5),
                    (14., 21.3),
                    (10., 21.3),
                    (9.4, 18.5),
                    (7.7, 17.5),
                    (4.95, 18.4),
                    (2.95, 14.9),
                    (5.05, 13.),
                    (5.05, 11.),
                    (2.95, 9.1),
                    (4.95, 5.6),
                    (7.7, 6.5),
                    (9.4, 5.5),
                ],
                1.,
            ),
            Oval(12., 12., 3., 3., false),
        ],
        Wifi => &[
            Arc(12., 18.6, 13.6, -44., 44.),
            Arc(12., 18.6, 9.1, -44., 44.),
            Arc(12., 18.6, 4.7, -44., 44.),
            Dot(12., 18.9, 1.55),
        ],
        Bluetooth => &[Run(
            &[
                (6.6, 7.4),
                (17., 16.6),
                (12., 21.),
                (12., 3.),
                (17., 7.4),
                (6.6, 16.6),
            ],
            0.7,
        )],
        // Long rays on the axes and points between them.
        Sun => &[
            Oval(12., 12., 4.3, 4.3, true),
            Run(&[(12., 2.6), (12., 4.6)], 0.),
            Run(&[(12., 19.4), (12., 21.4)], 0.),
            Run(&[(2.6, 12.), (4.6, 12.)], 0.),
            Run(&[(19.4, 12.), (21.4, 12.)], 0.),
            Dot(6.1, 6.1, 1.15),
            Dot(17.9, 6.1, 1.15),
            Dot(6.1, 17.9, 1.15),
            Dot(17.9, 17.9, 1.15),
        ],
        Moon => &[CRESCENT],
        Night => &[CRESCENT, Star(17.6, 6.4, 4.)],
        // The outline stops short of the bar, so the two never touch.
        BellOff => &[
            Drawn(
                6.4,
                9.4,
                &[Curve(6.4, 13., 6.8, 14.4, 5.1, 16.4), Line(14., 16.4)],
                false,
            ),
            Drawn(
                8.9,
                4.5,
                &[
                    Curve(9.8, 3.9, 10.9, 3.6, 12., 3.6),
                    Curve(15.1, 3.6, 17.6, 6., 17.6, 9.6),
                    Curve(17.6, 11.6, 17.6, 12.9, 18., 14.2),
                ],
                false,
            ),
            Drawn(10., 19.7, &[Curve(11., 21.1, 13., 21.1, 14., 19.7)], false),
            Run(&[(4., 4.), (20., 20.)], 0.),
        ],
        Airplane => &[Body(
            &[
                (10.2, 9.2),
                (10.2, 5.4),
                (12., 2.5),
                (13.8, 5.4),
                (13.8, 9.2),
                (21.2, 13.8),
                (21.2, 16.2),
                (13.8, 14.2),
                (13.8, 18.),
                (16.2, 19.9),
                (16.2, 21.5),
                (12., 20.5),
                (7.8, 21.5),
                (7.8, 19.9),
                (10.2, 18.),
                (10.2, 14.2),
                (2.8, 16.2),
                (2.8, 13.8),
            ],
            1.,
        )],
        Volume => &[
            SPEAKER,
            Arc(11.4, 12., 4.8, 48., 132.),
            Arc(11.4, 12., 9., 48., 132.),
        ],
        VolumeLow => &[SPEAKER, Arc(11.4, 12., 4.8, 48., 132.)],
        Mute => &[
            SPEAKER,
            Run(&[(16., 9.4), (21.2, 14.6)], 0.),
            Run(&[(21.2, 9.4), (16., 14.6)], 0.),
        ],
        Headphones => &[
            Drawn(
                3.6,
                14.6,
                &[
                    Line(3.6, 12.),
                    Curve(3.6, 7.36, 7.36, 3.6, 12., 3.6),
                    Curve(16.64, 3.6, 20.4, 7.36, 20.4, 12.),
                    Line(20.4, 14.6),
                ],
                false,
            ),
            Block(2.7, 13.2, 5., 7.4, 2.2),
            Block(16.3, 13.2, 5., 7.4, 2.2),
        ],
        Ethernet => &[
            Body(
                &[
                    (3., 4.2),
                    (21., 4.2),
                    (21., 16.2),
                    (17., 16.2),
                    (17., 20.2),
                    (7., 20.2),
                    (7., 16.2),
                    (3., 16.2),
                ],
                1.8,
            ),
            Comb(12., 9.3, 3.7, 1.8, &[4.6, 4.6, 4.6]),
        ],
        Mic => &[
            Pane(8.5, 2.7, 7., 11.4, 3.5),
            Arc(12., 11., 7., 98., 262.),
            Run(&[(12., 18.), (12., 21.2)], 0.),
            Dot(12., 6.7, 1.15),
        ],
        Display => &[SCREEN, STEM, FOOT, Run(&[(6.4, 7.6), (9.4, 7.6)], 0.)],
        DisplayOff => &[
            SCREEN,
            STEM,
            FOOT,
            Run(&[(9.6, 7.8), (14.4, 12.6)], 0.),
            Run(&[(14.4, 7.8), (9.6, 12.6)], 0.),
        ],
        Keyboard => &[
            Pane(2.4, 5.4, 19.2, 13.2, 3.),
            Points(12., 9.5, 3.7, 1., 1.1, 4, &[15]),
            Run(&[(8.2, 14.7), (15.8, 14.7)], 0.),
        ],
        Network => &[
            Oval(12., 12., 9., 9., true),
            Oval(12., 12., 4., 9., false),
            Run(&[(3., 12.), (21., 12.)], 0.),
        ],
        Shield => &[
            Drawn(
                12.,
                2.8,
                &[
                    Curve(14.3, 4.7, 17., 5.4, 19.6, 5.6),
                    Curve(20.2, 13.1, 17.6, 18.4, 12., 21.2),
                    Curve(6.4, 18.4, 3.8, 13.1, 4.4, 5.6),
                    Curve(7., 5.4, 9.7, 4.7, 12., 2.8),
                ],
                true,
            ),
            Run(&[(8.7, 11.8), (11.1, 14.2), (15.4, 9.5)], 0.5),
        ],
        Battery => &[
            Pane(2.4, 6.8, 17., 10.4, 3.),
            Run(&[(21.8, 10.4), (21.8, 13.6)], 0.),
            Block(5.1, 9.5, 7.8, 5., 1.3),
        ],
        // One knob open and one set.
        Sliders => &[
            Run(&[(3., 7.4), (6., 7.4)], 0.),
            Oval(8.9, 7.4, 2.9, 2.9, true),
            Run(&[(11.8, 7.4), (21., 7.4)], 0.),
            Run(&[(3., 16.6), (12.6, 16.6)], 0.),
            Dot(15.1, 16.6, 3.5),
            Run(&[(17.6, 16.6), (21., 16.6)], 0.),
        ],
        Grid => &[
            Pane(3.1, 3.1, 7.2, 7.2, 1.8),
            Pane(13.7, 3.1, 7.2, 7.2, 1.8),
            Pane(3.1, 13.7, 7.2, 7.2, 1.8),
            Block(12.8, 12.8, 9., 9., 2.2),
        ],
        Folder => &[
            Body(
                &[
                    (3., 4.8),
                    (8.8, 4.8),
                    (11., 7.4),
                    (21., 7.4),
                    (21., 19.2),
                    (3., 19.2),
                ],
                2.2,
            ),
            Run(&[(14., 15.4), (17.2, 15.4)], 0.),
        ],
        FolderOpen => &[
            Run(
                &[
                    (3.2, 16.8),
                    (3.2, 4.8),
                    (8.6, 4.8),
                    (10.8, 7.4),
                    (18.4, 7.4),
                    (18.4, 10.6),
                ],
                2.2,
            ),
            Body(&[(6.4, 10.8), (22., 10.8), (18.9, 19.2), (3.3, 19.2)], 2.),
        ],
        File => &[
            PAGE,
            Run(&[(13.2, 3.4), (13.2, 8.6), (18.4, 8.6)], 1.4),
            Run(&[(8.6, 13.), (15.4, 13.)], 0.),
            Run(&[(8.6, 16.8), (12.4, 16.8)], 0.),
        ],
        Image => &[
            Pane(3., 3.8, 18., 16.4, 3.2),
            Run(
                &[
                    (3.8, 17.2),
                    (8.7, 13.4),
                    (11.8, 15.9),
                    (16., 11.2),
                    (20.4, 15.4),
                ],
                1.4,
            ),
            Dot(8.3, 8.8, 1.75),
        ],
        Code => &[
            Run(&[(7.4, 6.8), (2.8, 12.), (7.4, 17.2)], 0.8),
            Run(&[(16.6, 6.8), (21.2, 12.), (16.6, 17.2)], 0.8),
            Run(&[(13.8, 4.8), (10.2, 19.2)], 0.),
        ],
        Terminal => &[CONSOLE, PROMPT, Run(&[(12.6, 15.), (17., 15.)], 0.)],
        Search => &[
            Oval(10.4, 10.4, 7.2, 7.2, true),
            Run(&[(15.8, 15.8), (20.8, 20.8)], 0.),
            Arc(10.4, 10.4, 3.7, -84., -14.),
        ],
        // A loop of rope that runs through its own knot, and the loose end.
        // It is left clear inside: with tone it reads as a speech bubble.
        Lasso => &[
            Drawn(
                7.6,
                14.3,
                &[
                    Curve(4.9, 13.2, 3.2, 11.3, 3.2, 9.2),
                    Curve(3.2, 5.8, 7.2, 3.2, 12.2, 3.2),
                    Curve(17.2, 3.2, 21.2, 5.8, 21.2, 9.2),
                    Curve(21.2, 12.6, 17.2, 15.2, 12.2, 15.2),
                    Curve(11.6, 15.2, 11., 15.2, 10.4, 15.1),
                ],
                false,
            ),
            Oval(7.6, 16.4, 2.3, 2.3, false),
            Drawn(
                9.3,
                17.9,
                &[Curve(10.4, 19.6, 12.6, 20.8, 15.6, 20.8)],
                false,
            ),
        ],
        Sparkles | Mark => &[
            Drawn(
                10.2,
                4.6,
                &[
                    Curve(11.2, 10.2, 13., 12., 18.6, 13.),
                    Curve(13., 14., 11.2, 15.8, 10.2, 21.4),
                    Curve(9.2, 15.8, 7.4, 14., 1.8, 13.),
                    Curve(7.4, 12., 9.2, 10.2, 10.2, 4.6),
                ],
                true,
            ),
            Star(18.6, 5.8, 4.2),
        ],
        Play => &[Solid(&[(6., 3.2), (20.6, 12.), (6., 20.8)], 2.4)],
        Next => &[
            Solid(&[(3.8, 4.), (17., 12.), (3.8, 20.)], 2.2),
            Block(17.8, 4.4, 2.6, 15.2, 1.3),
        ],
        Prev => &[
            Solid(&[(20.2, 4.), (7., 12.), (20.2, 20.)], 2.2),
            Block(3.6, 4.4, 2.6, 15.2, 1.3),
        ],
        Pause => &[Comb(12., 12., 8.5, 4.7, &[16., 16.])],
        Copy => &[
            Run(&[(3.2, 14.8), (3.2, 3.2), (14.8, 3.2)], 3.),
            Pane(8., 8., 12.8, 12.8, 3.),
        ],
        External => &[
            Run(
                &[(10.2, 4.8), (4., 4.8), (4., 20.), (19.2, 20.), (19.2, 13.8)],
                2.8,
            ),
            Run(&[(11.4, 12.6), (20.2, 3.8)], 0.),
            Run(&[(14.4, 3.5), (20.5, 3.5), (20.5, 9.6)], 0.8),
        ],
        // A tack seen from the side: cap, waist, collar and needle.
        Pin => &[
            Body(
                &[
                    (7.4, 3.2),
                    (16.6, 3.2),
                    (15., 5.4),
                    (15., 9.6),
                    (18.4, 13.),
                    (18.4, 14.9),
                    (5.6, 14.9),
                    (5.6, 13.),
                    (9., 9.6),
                    (9., 5.4),
                ],
                1.,
            ),
            Run(&[(12., 14.9), (12., 21.2)], 0.),
        ],
        Check => &[Run(&[(4.4, 12.6), (9.6, 17.8), (19.6, 6.6)], 0.7)],
        Close => &[
            Run(&[(5.8, 5.8), (18.2, 18.2)], 0.),
            Run(&[(18.2, 5.8), (5.8, 18.2)], 0.),
        ],
        Right => &[Run(&[(9.2, 5.6), (15.6, 12.), (9.2, 18.4)], 0.8)],
        Left => &[Run(&[(14.8, 5.6), (8.4, 12.), (14.8, 18.4)], 0.8)],
        More => &[Points(12., 12., 7., 1., 1.75, 3, &[7])],
        Command => &[Drawn(
            9.,
            6.,
            &[
                Curve(9., 4.34, 7.66, 3., 6., 3.),
                Curve(4.34, 3., 3., 4.34, 3., 6.),
                Curve(3., 7.66, 4.34, 9., 6., 9.),
                Line(18., 9.),
                Curve(19.66, 9., 21., 7.66, 21., 6.),
                Curve(21., 4.34, 19.66, 3., 18., 3.),
                Curve(16.34, 3., 15., 4.34, 15., 6.),
                Line(15., 18.),
                Curve(15., 19.66, 16.34, 21., 18., 21.),
                Curve(19.66, 21., 21., 19.66, 21., 18.),
                Curve(21., 16.34, 19.66, 15., 18., 15.),
                Line(6., 15.),
                Curve(4.34, 15., 3., 16.34, 3., 18.),
                Curve(3., 19.66, 4.34, 21., 6., 21.),
                Curve(7.66, 21., 9., 19.66, 9., 18.),
                Line(9., 6.),
            ],
            true,
        )],
        Clock => &[
            Oval(12., 12., 9., 9., true),
            Run(&[(12., 6.8), (12., 12.), (15.4, 14.)], 0.4),
        ],
        Return => &[
            Run(&[(19.8, 5.2), (19.8, 13.8), (4.6, 13.8)], 3.),
            Run(&[(9., 9.2), (4.4, 13.8), (9., 18.4)], 0.7),
        ],
        // The Notch itself: a pill, its light and two lines.
        Hub => &[
            Pane(2.2, 6.4, 19.6, 11.2, 5.6),
            Dot(7.9, 12., 2.2),
            Run(&[(12.8, 10.2), (17.2, 10.2)], 0.),
            Run(&[(12.8, 13.8), (15.4, 13.8)], 0.),
        ],
        Camera => &[SHUTTER_KEY],
        TextScan => &[
            Run(&[(8., 8.4), (16., 8.4)], 0.),
            Run(&[(12., 8.4), (12., 16.2)], 0.),
        ],
        Wave => &[Comb(12., 12., 4., 2.4, &[5.2, 11.6, 18., 9.2, 4.])],
        Plus => &[
            Run(&[(12., 4.8), (12., 19.2)], 0.),
            Run(&[(4.8, 12.), (19.2, 12.)], 0.),
        ],
        Trash => &[
            Run(&[(4., 6.4), (20., 6.4)], 0.),
            Run(&[(9., 6.4), (9., 3.2), (15., 3.2), (15., 6.4)], 1.6),
            Run(&[(5.8, 6.4), (6.7, 20.8), (17.3, 20.8), (18.2, 6.4)], 2.4),
            Comb(12., 13.7, 4., 1.8, &[7.4, 7.4]),
        ],
        Drive => &[
            Run(&[(3.4, 13.6), (6.4, 4.2), (17.6, 4.2), (20.6, 13.6)], 2.4),
            Pane(2.8, 12.8, 18.4, 7.4, 2.6),
            Dot(17.2, 16.5, 1.3),
            Run(&[(6.6, 16.5), (10., 16.5)], 0.),
        ],
        Spacer => &[
            Run(&[(3.4, 5.4), (3.4, 18.6)], 0.),
            Run(&[(20.6, 5.4), (20.6, 18.6)], 0.),
            Run(&[(9.8, 9.2), (7., 12.), (9.8, 14.8)], 0.5),
            Run(&[(14.2, 9.2), (17., 12.), (14.2, 14.8)], 0.5),
            Run(&[(7.4, 12.), (16.6, 12.)], 0.),
        ],
        Divider => &[
            Pane(2.6, 8., 5.4, 8., 1.9),
            Run(&[(12., 3.2), (12., 20.8)], 0.),
            Pane(16., 8., 5.4, 8., 1.9),
        ],
        Stop => &[Block(5.4, 5.4, 13.2, 13.2, 3.4)],
        Pencil => &[
            Body(
                &[
                    (3.7, 20.3),
                    (4.9, 15.2),
                    (16.2, 3.9),
                    (20.1, 7.8),
                    (8.8, 19.1),
                ],
                1.,
            ),
            Run(&[(13.4, 6.7), (17.3, 10.6)], 0.),
        ],
        Video => &[Pane(2.4, 5.6, 13.4, 12.8, 3.2), LENS, Dot(6.7, 9.9, 1.6)],
        Film => &[
            Pane(3., 3.8, 18., 16.4, 3.2),
            Solid(&[(9.6, 7.8), (16.4, 12.), (9.6, 16.2)], 1.4),
        ],
        Power => &[
            Arc(12., 12.6, 8.5, 38., 322.),
            Run(&[(12., 3.), (12., 11.2)], 0.),
        ],
        Lock => &[LOCK_SHACKLE, LOCK_BODY, LOCK_HOLE],
        Restart => &[
            Arc(12., 12., 8.7, 108., 420.),
            Run(&[(20.4, 3.), (20.4, 8.2), (15.2, 8.2)], 0.9),
        ],
        SignOut => &[
            Run(&[(9.6, 3.6), (4.2, 3.6), (4.2, 20.4), (9.6, 20.4)], 2.8),
            Run(&[(9.8, 12.), (20.2, 12.)], 0.),
            Run(&[(16., 7.6), (20.4, 12.), (16., 16.4)], 0.7),
        ],
        Agents => &[CONSOLE, PROMPT, Star(15.2, 12., 4.4)],
        Tray => &[
            Run(&[(3., 13.4), (5.9, 4.8), (18.1, 4.8), (21., 13.4)], 2.2),
            Body(
                &[
                    (3., 13.2),
                    (8.4, 13.2),
                    (10., 16.),
                    (14., 16.),
                    (15.6, 13.2),
                    (21., 13.2),
                    (21., 19.8),
                    (3., 19.8),
                ],
                1.5,
            ),
        ],
        // A paper note with its corner turned up.
        Memo => &[
            Body(
                &[
                    (3.8, 3.4),
                    (20.2, 3.4),
                    (20.2, 14.4),
                    (14., 20.6),
                    (3.8, 20.6),
                ],
                2.6,
            ),
            Run(&[(14., 20.), (14., 14.4), (19.6, 14.4)], 1.6),
            Run(&[(7.8, 8.2), (16.2, 8.2)], 0.),
            Run(&[(7.8, 12.2), (11., 12.2)], 0.),
        ],
        Reply => &[
            Body(
                &[
                    (3., 4.2),
                    (21., 4.2),
                    (21., 17.2),
                    (11.8, 17.2),
                    (7.2, 21.),
                    (7.2, 17.2),
                    (3., 17.2),
                ],
                3.2,
            ),
            Comb(12., 10.7, 3.8, 1.8, &[3.8, 7.6, 5.]),
        ],
        Memory => &[
            Body(
                &[
                    (5.4, 3.),
                    (18.6, 3.),
                    (18.6, 21.2),
                    (12., 16.6),
                    (5.4, 21.2),
                ],
                2.,
            ),
            Run(&[(9.2, 7.6), (14.8, 7.6)], 0.),
            Run(&[(9.2, 11.4), (12.2, 11.4)], 0.),
        ],
        Alarm => &[
            Oval(12., 13.2, 7.9, 7.9, true),
            Run(&[(2.8, 6.2), (5.8, 3.4)], 0.),
            Run(&[(18.2, 3.4), (21.2, 6.2)], 0.),
            Run(&[(12., 9.2), (12., 13.2), (14.6, 14.8)], 0.4),
        ],
        Timer => &[
            TIMER_CASE,
            TIMER_CROWN,
            TIMER_STEM,
            TIMER_HAND,
            Dot(12., 13.6, 1.3),
        ],
        Warning => &[
            Body(&[(12., 2.6), (22., 20.4), (2., 20.4)], 3.),
            Run(&[(12., 9.2), (12., 13.2)], 0.),
            Dot(12., 16.7, 1.2),
        ],
        Window => &[
            CONSOLE,
            Run(&[(2.6, 9.2), (21.4, 9.2)], 0.),
            Dot(6., 6.6, 1.),
            Dot(9.2, 6.6, 1.),
        ],
        // Two things standing on a shelf.
        Shelf => &[
            Pane(4., 9.4, 5.6, 8., 1.8),
            Pane(12.4, 3.6, 7.6, 13.8, 2.2),
            Run(&[(2.8, 20.8), (21.2, 20.8)], 0.),
            Dot(16.2, 7.6, 1.2),
        ],
        Identifier => &[
            Run(&[(9.8, 3.6), (7.4, 20.4)], 0.),
            Run(&[(16.8, 3.6), (14.4, 20.4)], 0.),
            Run(&[(4.2, 9.), (20.8, 9.)], 0.),
            Run(&[(3.2, 15.), (19.8, 15.)], 0.),
        ],
        Cloud => &[CLOUD],
        CloudOff => &[
            CLOUD,
            Run(&[(9.8, 10.6), (14.2, 15.)], 0.),
            Run(&[(14.2, 10.6), (9.8, 15.)], 0.),
        ],
        Degrees => &[
            Drawn(
                9.4,
                13.8,
                &[
                    Line(9.4, 5.4),
                    Curve(9.4, 3.96, 10.56, 2.8, 12., 2.8),
                    Curve(13.44, 2.8, 14.6, 3.96, 14.6, 5.4),
                    Line(14.6, 13.8),
                    Curve(15.9, 14.6, 16.6, 15.8, 16.6, 17.),
                    Curve(16.6, 19.4, 14.5, 21.3, 12., 21.3),
                    Curve(9.5, 21.3, 7.4, 19.4, 7.4, 17.),
                    Curve(7.4, 15.8, 8.1, 14.6, 9.4, 13.8),
                ],
                true,
            ),
            Run(&[(12., 9.), (12., 16.)], 0.),
            Dot(12., 17., 1.9),
        ],
        // The sun behind a cloud: neither one alone.
        Weather => &[
            Dot(8.4, 8.4, 3.2),
            Dot(8.4, 2.9, 1.),
            Dot(2.9, 8.4, 1.),
            Dot(4.4, 4.4, 1.),
            Dot(12.4, 4.4, 1.),
            WEATHER_CLOUD,
        ],
        // A page of days with today filled in.
        Calendar => &[
            Pane(3.4, 4.6, 17.2, 16., 3.),
            Run(&[(3.4, 9.6), (20.6, 9.6)], 0.),
            Comb(12., 3.8, 8., 1.8, &[3.6, 3.6]),
            Points(9.6, 13.4, 3.4, 1., 1., 2, &[3]),
            Points(7.9, 17., 1., 1., 1., 1, &[1]),
            Block(13.6, 13.2, 4., 4., 1.1),
        ],
        Music => &[
            Run(&[(9.2, 17.6), (9.2, 5.4), (20., 3.4), (20., 15.4)], 1.),
            Dot(6.6, 17.6, 2.8),
            Dot(17.4, 15.4, 2.8),
        ],
        // A pulse, and the point it has reached.
        Vitals => &[
            Run(
                &[
                    (2.6, 12.4),
                    (6.6, 12.4),
                    (9.6, 4.8),
                    (14., 19.6),
                    (16.6, 12.4),
                    (19., 12.4),
                ],
                1.,
            ),
            Dot(19.8, 12.4, 2.),
        ],
        SizeSmall => &[DISPLAY_PANE, Block(6.6, 6.6, 4.4, 4.4, 1.3)],
        SizeMedium => &[DISPLAY_PANE, Block(6.6, 6.6, 10.8, 4.4, 1.3)],
        SizeLarge => &[DISPLAY_PANE, Block(6.6, 6.6, 10.8, 10.8, 1.9)],
        Minus => &[Run(&[(4.8, 12.), (19.2, 12.)], 0.)],
        Resize => &[
            Run(&[(13.4, 3.8), (20.2, 3.8), (20.2, 10.6)], 1.),
            Run(&[(10.6, 20.2), (3.8, 20.2), (3.8, 13.4)], 1.),
            Run(&[(19.8, 4.2), (14., 10.)], 0.),
            Run(&[(4.2, 19.8), (10., 14.)], 0.),
        ],
        Unlock => &[OPEN_SHACKLE, LOCK_BODY, LOCK_HOLE],
        Eye => &[
            Drawn(
                2.4,
                12.,
                &[
                    Curve(4.4, 8., 8., 5.4, 12., 5.4),
                    Curve(16., 5.4, 19.6, 8., 21.6, 12.),
                    Curve(19.6, 16., 16., 18.6, 12., 18.6),
                    Curve(8., 18.6, 4.4, 16., 2.4, 12.),
                ],
                true,
            ),
            Dot(12., 12., 3.1),
        ],
        Hide => &[
            Drawn(
                6.2,
                7.3,
                &[
                    Curve(4.6, 8.5, 3.3, 10.1, 2.4, 12.),
                    Curve(4.4, 16., 8., 18.6, 12., 18.6),
                    Curve(13.6, 18.6, 15.1, 18.2, 16.5, 17.5),
                ],
                false,
            ),
            Drawn(
                10.2,
                5.6,
                &[
                    Curve(10.8, 5.5, 11.4, 5.4, 12., 5.4),
                    Curve(16., 5.4, 19.6, 8., 21.6, 12.),
                    Curve(21., 13.2, 20.3, 14.2, 19.4, 15.1),
                ],
                false,
            ),
            SLASH,
        ],
        Grip => &[Points(12., 12., 5.8, 5.8, 1.6, 2, &[3, 3, 3])],
        // Typed characters: a plus, a stroke, a ring and a cross.
        Characters => &[
            Run(&[(7., 4.), (7., 10.)], 0.),
            Run(&[(4., 7.), (10., 7.)], 0.),
            Run(&[(19.4, 4.2), (14.8, 9.8)], 0.),
            Oval(7., 17., 2.9, 2.9, false),
            Run(&[(14.4, 14.4), (19.6, 19.6)], 0.),
            Run(&[(19.6, 14.4), (14.4, 19.6)], 0.),
        ],
        Cells => &[Mesh(12., 12., 6.8, 4.6, &[0b110, 0b011, 0b001])],
        // A small body giving way to a larger one.
        ViewChange => &[
            Block(3., 3.2, 9.4, 6.4, 2.4),
            Pane(9.4, 12.6, 11.6, 8.2, 2.6),
            Run(&[(15.8, 6.4), (18.6, 6.4), (18.6, 9.4)], 2.4),
            Run(&[(6., 12.8), (6., 16.8), (6.4, 16.8)], 2.),
        ],
        // The companion's own face, ears up.
        Marten => &[
            Drawn(
                12.,
                20.8,
                &[
                    Curve(7.6, 20.8, 4., 17.2, 4., 12.6),
                    Curve(4., 10.6, 3.5, 9., 3.3, 7.),
                    Curve(3.1, 4.2, 6.1, 3., 8.3, 4.9),
                    Curve(9.1, 5.6, 10.4, 5.9, 12., 5.9),
                    Curve(13.6, 5.9, 14.9, 5.6, 15.7, 4.9),
                    Curve(17.9, 3., 20.9, 4.2, 20.7, 7.),
                    Curve(20.5, 9., 20., 10.6, 20., 12.6),
                    Curve(20., 17.2, 16.4, 20.8, 12., 20.8),
                ],
                true,
            ),
            Points(12., 12., 6.6, 1., 1.45, 2, &[3]),
            Dot(12., 16.6, 1.5),
        ],
        Sphere => &[Points(
            12.,
            12.,
            4.2,
            4.2,
            1.3,
            5,
            &[0b01110, 0b11111, 0b11111, 0b11111, 0b01110],
        )],
        Sign => &[
            Pane(3., 3., 18., 18., 4.4),
            Points(12., 12., 4., 4., 1.35, 3, &[0b010, 0b111, 0b010]),
        ],
        TextSize => &[
            Run(&[(9.4, 5.), (21., 5.)], 0.),
            Run(&[(15.2, 5.), (15.2, 19.4)], 0.),
            Run(&[(2.8, 11.4), (8.6, 11.4)], 0.),
            Run(&[(5.7, 11.4), (5.7, 19.4)], 0.),
        ],
        // A page being read out.
        Reader => &[
            Pane(2.8, 3.8, 11.2, 16.4, 2.8),
            Run(&[(6., 8.4), (10.8, 8.4)], 0.),
            Run(&[(6., 12.), (9.2, 12.)], 0.),
            Arc(11.4, 12., 6.2, 54., 126.),
            Arc(11.4, 12., 10., 54., 126.),
        ],
        Bell => &[BELL, CLAPPER],
        Download => &[
            Run(&[(12., 3.4), (12., 14.8)], 0.),
            Run(&[(7.2, 10.2), (12., 15.), (16.8, 10.2)], 0.7),
            Run(&[(3.6, 15.8), (3.6, 20.4), (20.4, 20.4), (20.4, 15.8)], 2.6),
        ],
        MicOff => &[
            Drawn(
                8.5,
                8.9,
                &[
                    Line(8.5, 10.6),
                    Curve(8.5, 12.5, 10., 14.1, 12., 14.1),
                    Curve(12.6, 14.1, 13.2, 13.9, 13.7, 13.6),
                ],
                false,
            ),
            Drawn(
                9.4,
                3.9,
                &[
                    Curve(10., 3.1, 10.9, 2.7, 12., 2.7),
                    Curve(13.9, 2.7, 15.5, 4.3, 15.5, 6.2),
                    Line(15.5, 9.7),
                ],
                false,
            ),
            Arc(12., 11., 7., 150., 262.),
            Arc(12., 11., 7., 98., 118.),
            Run(&[(12., 18.), (12., 21.2)], 0.),
            SLASH,
        ],
        // The same chevron as `Right`, a quarter turn either way.
        Up => &[Run(&[(5.6, 14.8), (12., 8.4), (18.4, 14.8)], 0.8)],
        Down => &[Run(&[(5.6, 9.2), (12., 15.6), (18.4, 9.2)], 0.8)],
        Record => &[Oval(12., 12., 8.8, 8.8, true), Dot(12., 12., 4.2)],
        // Two pins to a side at every size, so none of them crowd.
        Chip => &[
            Pane(5.2, 5.2, 13.6, 13.6, 3.),
            Block(9.4, 9.4, 5.2, 5.2, 1.4),
            Run(&[(9., 2.4), (9., 5.2)], 0.),
            Run(&[(15., 2.4), (15., 5.2)], 0.),
            Run(&[(9., 18.8), (9., 21.6)], 0.),
            Run(&[(15., 18.8), (15., 21.6)], 0.),
            Run(&[(2.4, 9.), (5.2, 9.)], 0.),
            Run(&[(2.4, 15.), (5.2, 15.)], 0.),
            Run(&[(18.8, 9.), (21.6, 9.)], 0.),
            Run(&[(18.8, 15.), (21.6, 15.)], 0.),
        ],
        House => &[
            Body(
                &[
                    (3.8, 10.4),
                    (12., 3.4),
                    (20.2, 10.4),
                    (20.2, 20.4),
                    (3.8, 20.4),
                ],
                1.8,
            ),
            Run(&[(9.4, 20.4), (9.4, 14.2), (14.6, 14.2), (14.6, 20.4)], 1.),
        ],
        Eject => &[
            Body(&[(12., 4.4), (20., 13.8), (4., 13.8)], 1.4),
            Run(&[(4., 19.2), (20., 19.2)], 0.),
        ],
        Cut => &[
            Oval(6.4, 17.6, 3.2, 3.2, true),
            Oval(17.6, 17.6, 3.2, 3.2, true),
            Run(&[(8.2, 15.), (16.4, 3.2)], 0.),
            Run(&[(15.8, 15.), (7.6, 3.2)], 0.),
        ],
        Paste => &[
            Pane(4.4, 4.8, 15.2, 16., 3.),
            Block(8.4, 2.6, 7.2, 4.4, 1.6),
            Run(&[(8.4, 12.2), (15.6, 12.2)], 0.),
            Run(&[(8.4, 16.2), (12.8, 16.2)], 0.),
        ],
        Share => &[
            Run(
                &[
                    (7.2, 9.8),
                    (4.4, 9.8),
                    (4.4, 20.6),
                    (19.6, 20.6),
                    (19.6, 9.8),
                    (16.8, 9.8),
                ],
                2.6,
            ),
            Run(&[(12., 14.8), (12., 3.4)], 0.),
            Run(&[(7.8, 7.4), (12., 3.2), (16.2, 7.4)], 0.8),
        ],
    }
}
