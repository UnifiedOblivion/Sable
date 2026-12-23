//! The family as the Settings window draws it.
//!
//! Settings is a web page, so its marks are written out from the drawings
//! here into `ui/src/glyphs.ts`: one hand draws both, and they cannot part.
//! Each mark is fitted for every size the page asks for at small sizes, and
//! kept once as it stands for the rest. The marks only Settings needs are
//! drawn below by the same rules.
//!
//! After a change to a drawing, write the file again with
//! `SABLE_GLYPHS=write cargo test -p render --lib settings_marks`.
use super::family::{self, Part, Part::*};
use super::fit::{Fit, GRID};
use super::*;
use crate::Path::*;
use std::fmt::Write;

/// Every size with a fitting of its own. Sizes between two take the lower.
const SIZES: [u8; 8] = [12, 13, 14, 15, 16, 18, 20, 24];
/// The same for the signs in flat colour, which the page shows less of.
const SIGN_SIZES: [u8; 5] = [14, 16, 18, 20, 22];
const SCREEN: Part = Pane(2.8, 4.2, 18.4, 15.6, 3.2);

/// What each name in Settings is drawn as.
#[rustfmt::skip]
const SHARED: &[(&str, Glyph)] = &[
    ("agents", Glyph::Agents), ("alarm", Glyph::Alarm), ("alert", Glyph::Warning),
    ("app", Glyph::Window), ("battery", Glyph::Battery), ("bell", Glyph::Bell),
    ("bin", Glyph::Trash), ("bluetooth", Glyph::Bluetooth), ("calendar", Glyph::Calendar),
    ("camera", Glyph::Camera), ("cells", Glyph::Cells), ("characters", Glyph::Characters),
    ("check", Glyph::Check), ("chip", Glyph::Chip), ("clock", Glyph::Clock),
    ("close", Glyph::Close), ("cloud", Glyph::Cloud), ("code", Glyph::Code),
    ("command", Glyph::Command), ("controls", Glyph::Sliders), ("copy", Glyph::Copy),
    ("displayoff", Glyph::DisplayOff), ("divider", Glyph::Divider), ("down", Glyph::Down),
    ("download", Glyph::Download), ("drive", Glyph::Drive), ("ethernet", Glyph::Ethernet),
    ("external", Glyph::External), ("eye", Glyph::Eye), ("film", Glyph::Film),
    ("folder", Glyph::Folder), ("gear", Glyph::Gear), ("globe", Glyph::Network),
    ("grid", Glyph::Grid), ("grip", Glyph::Grip), ("headphones", Glyph::Headphones),
    ("hide", Glyph::Hide), ("hub", Glyph::Hub), ("image", Glyph::Image), ("keyboard", Glyph::Keyboard),
    ("lasso", Glyph::Lasso), ("lock", Glyph::Lock), ("marten", Glyph::Marten),
    ("memo", Glyph::Memo), ("memory", Glyph::Memory), ("mic", Glyph::Mic),
    ("micoff", Glyph::MicOff), ("minimize", Glyph::Minus), ("minus", Glyph::Minus),
    ("monitor", Glyph::Display), ("moon", Glyph::Moon), ("more", Glyph::More),
    ("music", Glyph::Music), ("mute", Glyph::Mute), ("next", Glyph::Next),
    ("note", Glyph::File), ("pause", Glyph::Pause), ("pen", Glyph::Pencil),
    ("pin", Glyph::Pin), ("play", Glyph::Play), ("plus", Glyph::Plus),
    ("power", Glyph::Power), ("prev", Glyph::Prev), ("previous", Glyph::Left),
    ("reader", Glyph::Reader), ("record", Glyph::Record), ("reply", Glyph::Reply),
    ("resize", Glyph::Resize), ("restart", Glyph::Restart), ("retry", Glyph::Restart),
    ("right", Glyph::Right), ("search", Glyph::Search), ("shelf", Glyph::Shelf),
    ("shield", Glyph::Shield), ("sign", Glyph::Sign), ("sizeLarge", Glyph::SizeLarge),
    ("sizeMedium", Glyph::SizeMedium), ("sizeSmall", Glyph::SizeSmall),
    ("sound", Glyph::Volume), ("spacer", Glyph::Spacer), ("sparkle", Glyph::Sparkles),
    ("sphere", Glyph::Sphere), ("stop", Glyph::Stop), ("sun", Glyph::Sun),
    ("textScan", Glyph::TextScan), ("textSize", Glyph::TextSize),
    ("thermometer", Glyph::Degrees), ("timer", Glyph::Timer), ("trash", Glyph::Trash),
    ("tray", Glyph::Tray), ("unlock", Glyph::Unlock), ("up", Glyph::Up),
    ("viewChange", Glyph::ViewChange), ("vitals", Glyph::Vitals), ("wave", Glyph::Wave),
    ("weather", Glyph::Weather), ("wifi", Glyph::Wifi),
];
/// Marks whose parts move by themselves, so each part is written alone.
const LOOSE: &[&str] = &[
    "battery", "bell", "bin", "calendar", "camera", "download", "lock", "micoff", "timer", "trash",
    "unlock", "wave",
];
/// The marks that only Settings has a use for.
const OWN: &[(&str, &[Part])] = &[
    (
        "sidebar",
        &[
            SCREEN,
            Run(&[(9.2, 4.2), (9.2, 19.8)], 0.),
            Block(5., 7.6, 2.2, 1.8, 0.6),
            Block(5., 11.2, 2.2, 1.8, 0.6),
        ],
    ),
    ("side", &[SCREEN, Block(15.2, 7.8, 3.6, 8.4, 1.6)]),
    ("notch", &[SCREEN, Block(7.4, 4.2, 9.2, 4.6, 2.)]),
    (
        "dock",
        &[
            Pane(2.4, 7.4, 19.2, 9.2, 3.4),
            Block(5.6, 10.4, 3.2, 3.2, 0.9),
            Block(10.4, 10.4, 3.2, 3.2, 0.9),
            Block(15.2, 10.4, 3.2, 3.2, 0.9),
        ],
    ),
    (
        "control",
        &[
            Pane(2.8, 3.6, 18.4, 7., 3.5),
            Dot(6.9, 7.1, 1.7),
            Pane(2.8, 13.4, 18.4, 7., 3.5),
            Dot(17.1, 16.9, 1.7),
        ],
    ),
    (
        "drop",
        &[
            Drawn(
                12.,
                2.8,
                &[
                    Curve(16., 7.4, 18.8, 10.8, 18.8, 14.4),
                    Curve(18.8, 18.2, 15.8, 21.2, 12., 21.2),
                    Curve(8.2, 21.2, 5.2, 18.2, 5.2, 14.4),
                    Curve(5.2, 10.8, 8., 7.4, 12., 2.8),
                ],
                true,
            ),
            Arc(12., 14.4, 3.2, 184., 262.),
        ],
    ),
    (
        "motion",
        &[
            Drawn(3.4, 18.4, &[Curve(10.8, 18.4, 8., 5.8, 15.4, 5.8)], false),
            Dot(18.2, 5.8, 2.6),
            Run(&[(3.4, 5.8), (7.2, 5.8)], 0.),
            Run(&[(15.4, 18.4), (20.6, 18.4)], 0.),
        ],
    ),
    (
        "sections",
        &[
            Dot(4.4, 6., 1.4),
            Dot(4.4, 12., 1.4),
            Dot(4.4, 18., 1.4),
            Run(&[(9., 6.), (20.6, 6.)], 0.),
            Run(&[(9., 12.), (18., 12.)], 0.),
            Run(&[(9., 18.), (15.4, 18.)], 0.),
        ],
    ),
    (
        "concise",
        &[
            Run(&[(3.8, 7.), (20.2, 7.)], 0.),
            Run(&[(7., 12.), (17., 12.)], 0.),
            Run(&[(10., 17.), (14., 17.)], 0.),
        ],
    ),
    (
        "nib",
        &[
            Body(
                &[
                    (12., 2.6),
                    (18.2, 11.4),
                    (14.8, 21.2),
                    (9.2, 21.2),
                    (5.8, 11.4),
                ],
                1.8,
            ),
            Run(&[(12., 5.), (12., 11.)], 0.),
            Dot(12., 13.2, 1.7),
        ],
    ),
    (
        "updates",
        &[
            Arc(12., 12., 8.7, 108., 420.),
            Run(&[(20.4, 3.), (20.4, 8.2), (15.2, 8.2)], 0.9),
            Run(&[(12., 7.8), (12., 15.8)], 0.),
            Run(&[(8.8, 12.8), (12., 16.), (15.2, 12.8)], 0.5),
        ],
    ),
    (
        "history",
        &[
            Arc(12., 12., 8.7, -60., 252.),
            Run(&[(3.6, 3.), (3.6, 8.2), (8.8, 8.2)], 0.9),
            Run(&[(12., 7.6), (12., 12.), (15.4, 13.8)], 0.5),
        ],
    ),
    (
        "reset",
        &[
            Arc(12., 12., 8.7, -60., 252.),
            Run(&[(3.6, 3.), (3.6, 8.2), (8.8, 8.2)], 0.9),
        ],
    ),
    (
        "mail",
        &[
            Pane(2.8, 4.6, 18.4, 14.8, 3.),
            Run(&[(4.2, 7.2), (12., 13.4), (19.8, 7.2)], 1.6),
        ],
    ),
    (
        "chat",
        &[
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
            Points(12., 10.7, 4., 4., 1.2, 3, &[0b111]),
        ],
    ),
    (
        "notes",
        &[
            Run(
                &[
                    (9.8, 20.4),
                    (3.6, 20.4),
                    (3.6, 3.2),
                    (17.6, 3.2),
                    (17.6, 9.4),
                ],
                2.8,
            ),
            Run(&[(7.4, 8.), (13.6, 8.)], 0.),
            Run(&[(7.4, 12.4), (9.6, 12.4)], 0.),
            Oval(16.8, 16.8, 4.6, 4.6, true),
            Run(&[(16.8, 14.6), (16.8, 16.8), (18.4, 17.8)], 0.3),
        ],
    ),
    (
        "connectors",
        &[
            Run(&[(10., 7.2), (2.8, 7.2), (2.8, 16.8), (10., 16.8)], 4.8),
            Run(&[(14., 7.2), (21.2, 7.2), (21.2, 16.8), (14., 16.8)], 4.8),
            Run(&[(8., 12.), (16., 12.)], 0.),
        ],
    ),
    (
        "appearance",
        &[
            Oval(12., 12., 8.8, 8.8, true),
            Full(
                12.,
                3.2,
                &[
                    Curve(16.86, 3.2, 20.8, 7.14, 20.8, 12.),
                    Curve(20.8, 16.86, 16.86, 20.8, 12., 20.8),
                ],
            ),
        ],
    ),
    ("maximize", &[Pane(4.4, 4.4, 15.2, 15.2, 2.4)]),
    (
        "restore",
        &[
            Pane(4., 8., 12., 12., 2.4),
            Run(&[(8., 4.), (20., 4.), (20., 16.)], 2.4),
        ],
    ),
    (
        "key",
        &[
            Oval(7.6, 12., 4.8, 4.8, true),
            Run(&[(12.4, 12.), (21.2, 12.), (21.2, 16.)], 0.6),
            Run(&[(17., 12.), (17., 15.)], 0.),
        ],
    ),
    (
        "secured",
        &[
            Drawn(
                7.8,
                10.4,
                &[
                    Line(7.8, 7.),
                    Curve(7.8, 4.8, 9.7, 3., 12., 3.),
                    Curve(14.3, 3., 16.2, 4.8, 16.2, 7.),
                    Line(16.2, 10.4),
                ],
                false,
            ),
            Pane(4.4, 10.4, 15.2, 10.6, 3.),
            Run(&[(9.2, 15.8), (11.3, 17.9), (15., 13.9)], 0.3),
        ],
    ),
    (
        "reroute",
        &[
            Drawn(
                3.2,
                17.6,
                &[
                    Line(4.6, 17.6),
                    Curve(11., 17.6, 9.4, 6.4, 15.8, 6.4),
                    Line(20.4, 6.4),
                ],
                false,
            ),
            Run(&[(17., 2.8), (20.6, 6.4), (17., 10.)], 0.5),
            Run(&[(3.2, 6.4), (6.6, 6.4)], 0.),
            Run(&[(15.4, 17.6), (20.6, 17.6)], 0.),
        ],
    ),
    (
        "layers",
        &[
            Body(&[(12., 2.8), (21.6, 8.), (12., 13.2), (2.4, 8.)], 1.2),
            Run(&[(3., 12.4), (12., 17.2), (21., 12.4)], 0.9),
            Run(&[(3., 16.6), (12., 21.4), (21., 16.6)], 0.9),
        ],
    ),
    (
        "cursor",
        &[Body(
            &[(4.6, 3.6), (20.4, 10.4), (13.2, 13.2), (10.4, 20.4)],
            1.8,
        )],
    ),
    (
        "arrow",
        &[
            Run(&[(5.2, 18.8), (18.6, 5.4)], 0.),
            Run(&[(9.8, 5.2), (18.8, 5.2), (18.8, 14.2)], 0.9),
        ],
    ),
    ("rect", &[Pane(3., 5.4, 18., 13.2, 2.6)]),
    ("ellipse", &[Oval(12., 12., 9.2, 6.8, true)]),
    (
        "highlighter",
        &[
            Body(&[(9., 11.4), (16.4, 3.4), (21., 8.), (13., 15.4)], 1.6),
            Run(&[(9., 11.8), (6., 17.2), (12.6, 15.2)], 0.8),
            Run(&[(3.4, 20.8), (13., 20.8)], 0.),
        ],
    ),
    ("redact", &[Mesh(12., 12., 6., 5., &[0b101, 0b010, 0b101])]),
    (
        "type",
        &[
            Run(&[(4.8, 7.4), (4.8, 4.2), (19.2, 4.2), (19.2, 7.4)], 0.9),
            Run(&[(12., 4.2), (12., 19.8)], 0.),
            Run(&[(8.8, 19.8), (15.2, 19.8)], 0.),
        ],
    ),
    (
        "step",
        &[
            Oval(12., 12., 8.8, 8.8, true),
            Run(&[(9.8, 9.6), (12., 7.8), (12., 16.4)], 0.4),
        ],
    ),
    (
        "crop",
        &[
            Run(&[(6.8, 2.6), (6.8, 17.2), (21.4, 17.2)], 1.8),
            Run(&[(2.6, 6.8), (17.2, 6.8), (17.2, 21.4)], 1.8),
        ],
    ),
    (
        "undo",
        &[
            Run(&[(8.4, 4.4), (3.8, 9.), (8.4, 13.6)], 0.6),
            Drawn(
                4.2,
                9.,
                &[
                    Line(14.8, 9.),
                    Curve(17.9, 9., 20.4, 11.4, 20.4, 14.5),
                    Curve(20.4, 17.6, 17.9, 20., 14.8, 20.),
                    Line(9.6, 20.),
                ],
                false,
            ),
        ],
    ),
    (
        "redo",
        &[
            Run(&[(15.6, 4.4), (20.2, 9.), (15.6, 13.6)], 0.6),
            Drawn(
                19.8,
                9.,
                &[
                    Line(9.2, 9.),
                    Curve(6.1, 9., 3.6, 11.4, 3.6, 14.5),
                    Curve(3.6, 17.6, 6.1, 20., 9.2, 20.),
                    Line(14.4, 20.),
                ],
                false,
            ),
        ],
    ),
    (
        "dictation",
        &[
            Pane(5., 3.2, 5.6, 10., 2.8),
            Arc(7.8, 10.2, 5.2, 96., 264.),
            Run(&[(7.8, 15.4), (7.8, 20.4)], 0.),
            Run(&[(15.4, 6.2), (21.2, 6.2)], 0.),
            Run(&[(16.4, 12.), (21.2, 12.)], 0.),
            Run(&[(13.4, 17.8), (21.2, 17.8)], 0.),
        ],
    ),
    (
        "save",
        &[
            Pane(3.4, 3.4, 17.2, 17.2, 3.),
            Run(&[(8., 3.4), (8., 8.2), (15.6, 8.2), (15.6, 3.4)], 0.9),
            Run(&[(7.6, 20.6), (7.6, 14.), (16.4, 14.), (16.4, 20.6)], 0.9),
        ],
    ),
    (
        "star",
        &[Body(
            &[
                (12., 2.6),
                (14.8, 8.7),
                (21.6, 9.5),
                (16.5, 14.1),
                (17.9, 20.9),
                (12., 17.5),
                (6.1, 20.9),
                (7.5, 14.1),
                (2.4, 9.5),
                (9.2, 8.7),
            ],
            1.,
        )],
    ),
];

/// A number with no more of it than shows.
fn number(v: f32) -> String {
    let v = (v * 100.).round() / 100.;
    let text = format!("{}", if v == 0. { 0. } else { v });
    match text.strip_prefix("0.") {
        Some(rest) => format!(".{rest}"),
        None => text.replacen("-0.", "-.", 1),
    }
}
/// One part's outline as an SVG path, each step told from the last.
struct Outline {
    d: String,
    at: (f32, f32),
}
impl Outline {
    fn from(x: f32, y: f32) -> Self {
        // Later steps are told from where the page puts the pen, not from
        // where it was asked for, so what is rounded off never adds up.
        let at = ((x * 100.).round() / 100., (y * 100.).round() / 100.);
        Self {
            d: format!("M{} {}", number(x), number(y)),
            at,
        }
    }
    fn step(&mut self, letter: char, points: &[(f32, f32)]) {
        let mut text = String::new();
        let mut last = self.at;
        for (i, p) in points.iter().enumerate() {
            let by = (p.0 - self.at.0, p.1 - self.at.1);
            // A curve's ends have to meet its neighbours. Its pull does not.
            let pull = i + 1 < points.len();
            for (j, v) in [by.0, by.1].into_iter().enumerate() {
                let n = number(if pull { (v * 10.).round() / 10. } else { v });
                if i + j > 0 && !n.starts_with('-') {
                    text.push(' ')
                }
                text.push_str(&n)
            }
            let near = |v: f32| (v * 100.).round() / 100.;
            last = (self.at.0 + near(by.0), self.at.1 + near(by.1))
        }
        write!(self.d, "{letter}{text}").unwrap();
        self.at = last
    }
    fn path(&mut self, step: Path) {
        match step {
            Move(x, y) => self.step('m', &[(x, y)]),
            Line(x, y) if (y - self.at.1).abs() < 0.005 => {
                if (x - self.at.0).abs() >= 0.005 {
                    write!(self.d, "h{}", number(x - self.at.0)).unwrap();
                    self.at.0 = x
                }
            }
            Line(x, y) if (x - self.at.0).abs() < 0.005 => {
                write!(self.d, "v{}", number(y - self.at.1)).unwrap();
                self.at.1 = y
            }
            Line(x, y) => self.step('l', &[(x, y)]),
            Curve(a, b, c, d, x, y) => self.step('c', &[(a, b), (c, d), (x, y)]),
        }
    }
}
/// Boxes and ovals are most of the family, and as paths most of the file. They
/// are written as `R` left top width height radius and `O` middle radii, which
/// `Icon.svelte` spells out.
fn boxed((x, y, w, h): (f32, f32, f32, f32), r: f32) -> String {
    let n = number;
    let r = r.min(w / 2.).min(h / 2.);
    format!("R{} {} {} {} {}", n(x), n(y), n(w), n(h), n(r))
}
fn oval(x: f32, y: f32, rx: f32, ry: f32) -> String {
    let n = number;
    format!("O{} {} {} {}", n(x), n(y), n(rx), n(ry))
}
/// The outlines of one part, each with how it is painted: `b` for a body with
/// tone and a line round it, `l` for a line and `f` for a solid.
fn outlines(part: &Part, fit: &Fit) -> Vec<(char, String)> {
    let ((ox, oy), k) = (fit.shift, fit.k);
    let sides = |x: f32, y: f32, w: f32, h: f32| {
        let ((l, t), (r, b)) = (fit.at((x, y)), fit.at((x + w, y + h)));
        (l + ox, t + oy, r - l, b - t)
    };
    let moved = |p: (f32, f32)| (p.0 + ox, p.1 + oy);
    let shifted = |step: Path| match step {
        Move(x, y) => Move(x + ox, y + oy),
        Line(x, y) => Line(x + ox, y + oy),
        Curve(a, b, c, d, x, y) => Curve(a + ox, b + oy, c + ox, d + oy, x + ox, y + oy),
    };
    let drawn = |start: (f32, f32), steps: Vec<Path>, closed: bool| {
        let start = moved(start);
        let mut outline = Outline::from(start.0, start.1);
        steps.into_iter().for_each(|s| outline.path(shifted(s)));
        if closed {
            outline.d.push('z')
        }
        outline.d
    };
    let figure = |points: &[(f32, f32)], r: f32, closed: bool| {
        let set: Vec<_> = points.iter().map(|p| fit.at(*p)).collect();
        let mut steps = vec![];
        let start = family::soften(&set, r * k, closed, |s| steps.push(s));
        drawn(start, steps, closed)
    };
    let mut out = vec![];
    match *part {
        Pane(x, y, w, h, r) => out.push(('b', boxed(sides(x, y, w, h), r * k))),
        Block(x, y, w, h, r) => out.push(('f', boxed(sides(x, y, w, h), r * k))),
        Oval(x, y, rx, ry, tone) => {
            let (l, t, w, h) = sides(x - rx, y - ry, 2. * rx, 2. * ry);
            let d = oval(l + w / 2., t + h / 2., w / 2., h / 2.);
            out.push((if tone { 'b' } else { 'l' }, d))
        }
        Dot(x, y, r) => {
            let (x, y, r) = fit.dot(x, y, r);
            let (x, y) = moved((x, y));
            out.push((
                'f',
                if r < 1.25 && !fit.is_free() {
                    boxed((x - r, y - r, 2. * r, 2. * r), 0.)
                } else {
                    oval(x, y, r, r)
                },
            ))
        }
        Comb(x, y, pitch, wide, tall) => fit.comb((x, y), pitch, wide, tall, |(x, y, w, h)| {
            let (x, y) = moved((x, y));
            out.push(('f', boxed((x, y, w, h), 1.7 * k)))
        }),
        Points(x, y, across, down, r, cols, rows) => {
            fit.points((x, y), (across, down), r, cols, rows, |x, y, d| {
                let (x, y) = moved((x, y));
                let r = if d < 2.5 && !fit.is_free() {
                    0.
                } else {
                    d / 2.
                };
                out.push(('f', boxed((x, y, d, d), r)))
            })
        }
        Mesh(x, y, pitch, side, rows) => {
            fit.mesh((x, y), pitch, side, rows, |x, y, d, filled| {
                let (x, y) = moved((x, y));
                let r = d * 0.22;
                if filled {
                    return out.push(('f', boxed((x, y, d, d), r)));
                }
                // A hollow cell, cut from a solid one.
                let line = fit.stroke.min(d / 3.).max(1.);
                let line = if fit.is_free() { line } else { line.round() };
                let hole = d - 2. * line;
                let n = number;
                let hole = format!(
                    "M{} {}v{}h{}v{}z",
                    n(x + line),
                    n(y + line),
                    n(hole),
                    n(hole),
                    n(-hole)
                );
                out.push(('f', boxed((x, y, d, d), r) + &hole))
            })
        }
        Body(points, r) => out.push(('b', figure(points, r, true))),
        Run(points, r) => out.push(('l', figure(points, r, false))),
        Solid(points, r) => out.push(('f', figure(points, r, true))),
        Arc(x, y, r, from, to) => {
            let mut steps = vec![];
            let start = family::arc(fit.arc((x, y, r), from, to), from, to, |s| steps.push(s));
            out.push(('l', drawn(start, steps, false)))
        }
        Drawn(x, y, steps, closed) => {
            let steps = steps.iter().map(|s| fit.path(*s)).collect();
            let d = drawn(fit.at((x, y)), steps, closed);
            out.push((if closed { 'b' } else { 'l' }, d))
        }
        Full(x, y, steps) => {
            let steps = steps.iter().map(|s| fit.path(*s)).collect();
            out.push(('f', drawn(fit.at((x, y)), steps, true)))
        }
        Star(x, y, r) => {
            let (x, y, r) = fit.star(x, y, r);
            let (start, steps) = family::star(x, y, r);
            out.push(('f', drawn(start, steps.to_vec(), true)))
        }
    }
    out
}
/// A mark as one line of text: its outlines with their letters, `;` between
/// those that are not painted alike or have to move alone.
fn told(parts: &[&Part], fit: &Fit, loose: bool) -> String {
    let mut out = String::new();
    let mut last = ' ';
    for (kind, d) in parts.iter().flat_map(|p| outlines(p, fit)) {
        if loose || kind != last {
            if !out.is_empty() {
                out.push(';')
            }
            out.push(kind)
        }
        out.push_str(&d);
        last = kind
    }
    out
}
fn sheet() -> String {
    let mut out = String::from(
        "// Written from the drawings in crates/render/src/icons by the test `settings_marks`.\n\
         // Do not edit it here. Change a drawing there and write this file again.\n\
         /** The sizes in pixels with a drawing of their own. The last drawing of a mark is for all others. */\n",
    );
    let list = |v: &mut dyn Iterator<Item = String>| v.collect::<Vec<_>>().join(",");
    writeln!(
        out,
        "export const SIZES=[{}]",
        list(&mut SIZES.iter().map(u8::to_string))
    )
    .unwrap();
    let pens = SIZES.map(|s| Fit::new([].iter(), f32::from(s)).stroke);
    writeln!(
        out,
        "/** The weight of a line at each of them. */\nexport const PENS=[{}]",
        list(&mut pens.iter().map(|v| number(*v)))
    )
    .unwrap();
    out.push_str(
        "/** Each mark's outlines at each size: `b` a body with tone, `l` a line, `f` a solid. */\n\
         export const marks:Record<string,string[]>={\n",
    );
    let line =
        |out: &mut String, name: &str, at: &dyn Fn(Option<f32>) -> (Vec<&'static Part>, Fit)| {
            let loose = LOOSE.contains(&name);
            let sizes = SIZES.iter().map(|s| Some(f32::from(*s))).chain([None]);
            let told: Vec<_> = sizes
                .map(|size| {
                    let (parts, fit) = at(size);
                    format!("'{}'", told(&parts, &fit, loose))
                })
                .collect();
            writeln!(out, "{name}:[{}],", told.join(",")).unwrap()
        };
    for (name, g) in SHARED {
        line(&mut out, name, &|size| {
            let (frame, own) = family::parts(*g, size.unwrap_or(48.));
            let fit = size.map_or_else(|| Fit::free(GRID), |s| fitted(*g, s));
            (frame.iter().chain(own).collect(), fit)
        })
    }
    for (name, parts) in OWN {
        line(&mut out, name, &|size| {
            let fit = size.map_or_else(|| Fit::free(GRID), |s| Fit::new(parts.iter(), s));
            (parts.iter().collect(), fit)
        })
    }
    let pens = SIGN_SIZES.map(|s| Fit::new([].iter(), f32::from(s)).stroke);
    writeln!(
        out,
        "}}\n\
         /** The sizes a sign has a drawing of its own for, and the weight of a line at each. The last one is for all others. */\n\
         export const SIGN_SIZES=[{}]\n\
         export const SIGN_PENS=[{}]\n\
         export type Sign={{inks:[string,string][],at:string[][]}}\n\
         /** Status signs and skies in flat colour: for each layer its ink on a dark sheet and on a pale one, and its outlines at each size. */\n\
         export const signs:Record<string,Sign>={{",
        list(&mut SIGN_SIZES.iter().map(u8::to_string)),
        list(&mut pens.iter().map(|v| number(*v)))
    )
    .unwrap();
    let states = [
        AgentStatus::Waiting,
        AgentStatus::Completed,
        AgentStatus::Error,
    ]
    .map(|s| (format!("Agent{s:?}"), small::sign_layers(s)));
    let skies = WeatherSky::ALL
        .iter()
        .map(|s| (format!("{s:?}"), small::sky_layers(*s)));
    for (name, layers) in states.into_iter().chain(skies) {
        let inks = layers
            .iter()
            .map(|(_, night, day)| format!("['#{night:06x}','#{day:06x}']"));
        let at = |size: Option<u8>| {
            let fit = size.map_or_else(
                || Fit::free(GRID),
                |s| Fit::new(layers.iter().flat_map(|l| l.0), f32::from(s)),
            );
            let layers = layers.iter().map(|(parts, ..)| {
                format!("'{}'", told(&parts.iter().collect::<Vec<_>>(), &fit, false))
            });
            format!("[{}]", layers.collect::<Vec<_>>().join(","))
        };
        let sizes = SIGN_SIZES.iter().map(|s| Some(*s)).chain([None]);
        writeln!(
            out,
            "{name}:{{inks:[{}],at:[{}]}},",
            inks.collect::<Vec<_>>().join(","),
            sizes.map(at).collect::<Vec<_>>().join(",")
        )
        .unwrap()
    }
    out.push_str("}\n");
    out
}
/// The file Settings is built from is what the drawings here come to.
#[test]
fn settings_marks() {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/src/glyphs.ts");
    let sheet = sheet();
    if std::env::var("SABLE_GLYPHS").is_ok_and(|v| v == "write") {
        std::fs::write(&file, &sheet).unwrap();
    }
    let kept = std::fs::read_to_string(&file).unwrap_or_default();
    assert!(
        kept.replace("\r\n", "\n") == sheet,
        "ui/src/glyphs.ts is out of date. Run this test with SABLE_GLYPHS=write"
    );
}
