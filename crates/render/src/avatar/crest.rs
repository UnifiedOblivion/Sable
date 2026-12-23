//! Sable's mark where the whole marten has no room: the tray, the taskbar and
//! the title of a window.
//!
//! It is the same animal seen from the front, cut down to what a few pixels
//! can say: round ears, a dark mask with two lit eyes, an ivory muzzle and the
//! violet tail. Eyes and nose stand on whole pixels at every size.
use super::*;

/// The box the crest is drawn in.
const BOX: f32 = 24.;
/// The middle of the head, and the row the eyes stand on.
const MIDDLE: f32 = 10.5;
/// Where the eyes and the nose stand at a size, in pixels: the middle of the
/// head, an eye's width and height, the eyes' distance from the middle, the
/// top of the eyes, and the nose's width, height and top.
struct Face {
    middle: f32,
    eye: (f32, f32),
    apart: f32,
    brow: f32,
    nose: (f32, f32),
    tip: f32,
}
impl Face {
    fn of(size: f32) -> Self {
        let face = |middle, eye, apart, brow, nose, tip| Self {
            middle,
            eye,
            apart,
            brow,
            nose,
            tip,
        };
        match size as u32 {
            0..=17 => face(7., (2., 2.), 1., 7., (2., 1.), 10.),
            18..=21 => face(9., (2., 3.), 2., 8., (2., 1.), 13.),
            22..=27 => face(10., (3., 3.), 2., 10., (2., 2.), 15.),
            28..=35 => face(14., (3., 4.), 3., 13., (4., 2.), 20.),
            _ => {
                let k = size / BOX;
                let whole = |v: f32| (v * k).round();
                face(
                    whole(MIDDLE),
                    (whole(2.4), whole(3.)),
                    whole(2.2),
                    whole(10.),
                    ((k * 1.3).round() * 2., whole(1.5)),
                    whole(15.2),
                )
            }
        }
    }
}

const TAIL: (f32, f32, [Path; 4]) = (
    8.,
    22.4,
    [
        Curve(17., 24.6, 24.4, 17.4, 21.8, 4.6),
        Curve(20.6, 8.8, 16.6, 10.4, 16.6, 15.4),
        Curve(16.6, 18.6, 13.4, 20.4, 8., 20.),
        Line(8., 22.4),
    ],
);
const HEAD: (f32, f32, [Path; 4]) = (
    MIDDLE,
    4.4,
    [
        Curve(15.6, 4.4, 18.8, 7.8, 18.8, 12.2),
        Curve(18.8, 16.8, 14.8, 20., MIDDLE, 20.),
        Curve(6.2, 20., 2.2, 16.8, 2.2, 12.2),
        Curve(2.2, 7.8, 5.4, 4.4, MIDDLE, 4.4),
    ],
);
/// Its upper edge goes under each eye and up between them, so what is left
/// above it is the shape of a mask.
const MUZZLE: (f32, f32, [Path; 4]) = (
    2.5,
    13.2,
    [
        Curve(5.2, 16.4, 8.6, 15.4, MIDDLE, 12.8),
        Curve(12.4, 15.4, 15.8, 16.4, 18.5, 13.2),
        Curve(17.9, 17.4, 14.6, 20., MIDDLE, 20.),
        Curve(6.4, 20., 3.1, 17.4, 2.5, 13.2),
    ],
);
/// The mask, darker than the brow over it.
const MASK: (f32, f32, [Path; 4]) = (
    2.4,
    12.,
    [
        Curve(3.6, 7.8, 8.4, 7.6, MIDDLE, 9.6),
        Curve(12.6, 7.6, 17.4, 7.8, 18.6, 12.),
        Curve(17.6, 17.4, 12.8, 17.4, MIDDLE, 14.6),
        Curve(8.2, 17.4, 3.4, 17.4, 2.4, 12.),
    ],
);
/// The middle and the radius of an ear.
const EAR: (f32, f32, f32) = (5.4, 5.6, 3.2);

/// The crest in one colour, as a single figure: what is dark in the picture is
/// cut out of it, so it reads in any ink on any ground.
const FLAT: (f32, f32, [Path; 32]) = (
    3.3,
    8.,
    [
        // The head and its ears.
        Curve(1.4, 6., 2.4, 2.4, 5.4, 2.4),
        Curve(7., 2.4, 7.9, 3.3, 8.2, 4.6),
        Curve(9.7, 4.2, 11.3, 4.2, 12.8, 4.6),
        Curve(13.1, 3.3, 14., 2.4, 15.6, 2.4),
        Curve(18.6, 2.4, 19.6, 6., 17.7, 8.),
        Curve(18.4, 9.2, 18.8, 10.6, 18.8, 12.2),
        Curve(18.8, 16.8, 14.8, 20., 10.5, 20.),
        Curve(6.2, 20., 2.2, 16.8, 2.2, 12.2),
        Curve(2.2, 10.6, 2.6, 9.2, 3.3, 8.),
        // The mask.
        Move(3.6, 11.4),
        Curve(3.6, 9.4, 5.2, 8.4, 7.2, 8.4),
        Curve(8.8, 8.4, 9.6, 9.6, 10.5, 9.6),
        Curve(11.4, 9.6, 12.2, 8.4, 13.8, 8.4),
        Curve(15.8, 8.4, 17.4, 9.4, 17.4, 11.4),
        Curve(17.4, 13.4, 15.6, 14.6, 13.8, 14.6),
        Curve(12.2, 14.6, 11.6, 13.6, 10.5, 13.6),
        Curve(9.4, 13.6, 8.8, 14.6, 7.2, 14.6),
        Curve(5.4, 14.6, 3.6, 13.4, 3.6, 11.4),
        // The eyes.
        Move(5.8, 11.5),
        Curve(5.8, 9.5, 8.6, 9.5, 8.6, 11.5),
        Curve(8.6, 13.5, 5.8, 13.5, 5.8, 11.5),
        Move(12.4, 11.5),
        Curve(12.4, 9.5, 15.2, 9.5, 15.2, 11.5),
        Curve(15.2, 13.5, 12.4, 13.5, 12.4, 11.5),
        // The nose.
        Move(9.1, 16.1),
        Curve(9.1, 15.1, 11.9, 15.1, 11.9, 16.1),
        Curve(11.9, 17., 11., 17.6, 10.5, 17.6),
        Curve(10., 17.6, 9.1, 17., 9.1, 16.1),
        // The tail, a little way off.
        Move(8.6, 22.2),
        Curve(19.4, 25., 26.2, 16.4, 22.2, 4.2),
        Curve(20.6, 7.6, 20.1, 9.6, 20.1, 12.2),
        Curve(20.1, 17.6, 15.8, 22., 8.6, 22.2),
    ],
);
/// The crest in one colour as a file any page or printer can draw.
pub fn crest_svg(ink: &str) -> String {
    let mut d = format!("M{} {}", FLAT.0, FLAT.1);
    for step in FLAT.2 {
        d += &match step {
            Move(x, y) => format!("ZM{x} {y}"),
            Line(x, y) => format!("L{x} {y}"),
            Curve(a, b, c, e, x, y) => format!("C{a} {b} {c} {e} {x} {y}"),
        }
    }
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\"><title>Sable</title>\
         <path fill=\"{ink}\" fill-rule=\"evenodd\" d=\"{d}Z\"/></svg>\n"
    )
}

impl Canvas<'_> {
    /// The crest in colour, `size` whole pixels wide.
    pub fn crest(&self, x: f32, y: f32, size: f32, hue: u32) {
        let (k, face) = (size / BOX, Face::of(size));
        let pearl = mix(hue, 0xfffaf5, 0.77);
        let line = (size / 26.).round().max(1.);
        let coat = [(0., 0x7a7790, 1.), (0.5, 0x45425a, 1.), (1., 0x2a2838, 1.)];
        let rim = [
            (0., 0xffffff, 1.),
            (0.4, mix(hue, WHITE, 0.45), 1.),
            (1., hue, 1.),
        ];
        let set = |(sx, sy, path): (f32, f32, [Path; 4])| self.outline(sx, sy, &path, true);
        self.local(x, y, 1., || {
            // The head stands about its own middle, the tail behind it.
            self.local(face.middle - MIDDLE * k, 0., k, || {
                if let Some(tail) = set(TAIL) {
                    let fur = [
                        (0., 0xfff4e6, 1.),
                        (0.22, mix(hue, WHITE, 0.5), 1.),
                        (0.55, hue, 1.),
                        (1., mix(hue, 0x120928, 0.4), 1.),
                    ];
                    self.lit(&tail, (21., 4.), (12., 23.), &fur, 1., 0.)
                }
                for side in [-1., 1.] {
                    let (ex, ey, r) = EAR;
                    let ex = MIDDLE + side * (MIDDLE - ex);
                    self.disc(ex, ey, r, r, 0x1d1b28, 1.);
                    self.disc(ex, ey + 0.3, r * 0.5, r * 0.5, hue, 1.);
                    let inner = r - line / k / 2.;
                    self.circle_linear(
                        ex,
                        ey,
                        inner,
                        inner,
                        (ex, ey - r),
                        (ex, ey + r),
                        &rim,
                        line / k,
                    )
                }
                if let Some(head) = set(HEAD) {
                    self.lit(&head, (MIDDLE, 4.4), (MIDDLE, 14.), &coat, 1., 0.);
                    if let Some(mask) = set(MASK) {
                        self.solid(&mask, 0x0c0b13, 1., 0.)
                    }
                    self.lit(&head, (MIDDLE, 4.4), (MIDDLE, 20.), &rim, 1., line / k)
                }
                if let Some(muzzle) = set(MUZZLE) {
                    let ivory = [(0., 0xffffff, 1.), (0.6, 0xfff9f0, 1.), (1., pearl, 1.)];
                    self.lit(&muzzle, (MIDDLE, 13.4), (MIDDLE, 20.), &ivory, 1., 0.)
                }
            });
            self.face(&face, 0xffffff, 0x14121c)
        })
    }
    /// The eyes and the nose, on whole pixels.
    fn face(&self, face: &Face, eyes: u32, nose: u32) {
        let (w, h) = face.eye;
        let round = |v: f32| v * if v < 4. { 0.22 } else { 0.38 };
        for left in [face.middle - face.apart - w, face.middle + face.apart] {
            self.fill(left, face.brow, w, h, round(w), eyes, 1.)
        }
        let (w, h) = face.nose;
        let r = if h < 2. { 0. } else { h * 0.3 };
        self.fill(face.middle - w / 2., face.tip, w, h, r, nose, 1.)
    }
}
