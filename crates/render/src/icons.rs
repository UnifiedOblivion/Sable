use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Glyph {
    Gear,
    Wifi,
    Bluetooth,
    Sun,
    Moon,
    Night,
    BellOff,
    Airplane,
    Volume,
    Headphones,
    Ethernet,
    Mic,
    Display,
    DisplayOff,
    Keyboard,
    Network,
    Shield,
    Battery,
    Sliders,
    Grid,
    Folder,
    File,
    Image,
    Code,
    Terminal,
    Search,
    Lasso,
    Sparkles,
    Play,
    Pause,
    Prev,
    Next,
    Copy,
    External,
    FolderOpen,
    Pin,
    Check,
    Close,
    Right,
    More,
    Command,
    Clock,
    Return,
    Hub,
    Camera,
    Wave,
    Mark,
    Left,
    Plus,
    Trash,
    Mute,
    VolumeLow,
    Drive,
    Spacer,
    Divider,
    Stop,
    Pencil,
    Video,
    Film,
    Power,
    Lock,
    Restart,
    SignOut,
    Agents,
    Tray,
    Memo,
    Reply,
    Memory,
    Alarm,
    Timer,
    TextScan,
    Warning,
    Window,
    Shelf,
    Identifier,
}
impl Canvas<'_> {
    pub fn glyph(&self, g: Glyph, x: f32, y: f32, size: f32, n: u32) {
        use Glyph::*;
        if matches!(g, Film) {
            self.mark(crate::Mark::Clip(0.), x, y, size);
            return;
        }
        self.local(x, y, size / 24., || {
            let stroke = 1.85;
            let line = |points: &[(f32, f32)]| unsafe {
                for p in points.windows(2) {
                    self.rt.DrawLine(
                        pt(p[0].0, p[0].1),
                        pt(p[1].0, p[1].1),
                        self.ink(n, 1.),
                        stroke,
                        &self.r.pen,
                    )
                }
            };
            let arc = |id: u32, a, b, c, d, e, f, h, i| {
                if let Some(shape) = self.cached(id, || self.r.open_bezier(a, b, c, d, e, f, h, i))
                {
                    self.solid(&shape, n, 1., stroke)
                }
            };
            let ring = |a, b, w, h, r| self.ring(a, b, w, h, r, n, 1., stroke);
            let dot = |a, b| self.dot(a, b, 1.45, n, 1.);
            let bar = |a, b, w, h| self.fill(a, b, w, h, 0.95, n, 1.);
            match g {
                Film => unreachable!(),
                Agents => {
                    ring(2., 4., 20., 16., 3.5);
                    line(&[(6., 9.), (9., 12.), (6., 15.)]);
                    for (x, h) in [(12., 2.), (15., 4.5), (18., 7.)] {
                        bar(x - 0.9, 16. - h, 1.8, h);
                    }
                }
                Tray => {
                    line(&[(3., 13.), (6., 5.), (18., 5.), (21., 13.)]);
                    line(&[
                        (3., 13.),
                        (8., 13.),
                        (10., 16.),
                        (14., 16.),
                        (16., 13.),
                        (21., 13.),
                        (21., 20.),
                        (3., 20.),
                        (3., 13.),
                    ]);
                    bar(8., 8., 8., 2.);
                }
                Memo => {
                    ring(4., 3., 16., 18., 3.);
                    bar(7., 7., 10., 2.);
                    bar(7., 11., 10., 2.);
                    bar(7., 15., 6., 2.);
                }
                Reply => {
                    arc(0x351, 3., 10., 3., 1.5, 21., 1.5, 21., 10.);
                    arc(0x352, 21., 10., 21., 15., 17., 18., 11., 18.);
                    line(&[(11., 18.), (5., 21.), (6., 16.)]);
                    arc(0x353, 6., 16., 4., 14., 3., 13., 3., 10.);
                    for (x, h) in [(8., 3.), (12., 8.), (16., 5.)] {
                        bar(x - 1., 10.8 - h / 2., 2., h);
                    }
                }
                Memory => {
                    line(&[(5., 4.), (5., 21.), (12., 17.), (19., 21.), (19., 4.)]);
                    bar(4., 2.6, 16., 2.);
                    bar(8., 7., 8., 2.);
                    bar(8., 11., 5., 2.);
                }
                Alarm | Timer => {
                    ring(4., 6., 16., 16., 8.);
                    if matches!(g, Alarm) {
                        line(&[(2., 7.), (6., 3.)]);
                        line(&[(18., 3.), (22., 7.)]);
                        line(&[(12., 10.), (12., 14.), (15., 16.)]);
                    } else {
                        bar(8., 1.8, 8., 2.);
                        bar(11., 3., 2., 3.);
                        line(&[(18., 8.), (20., 6.)]);
                        line(&[(12., 14.), (15., 10.)]);
                        arc(0x354, 12., 19., 9., 19., 7., 17., 7., 14.);
                    }
                }
                TextScan => {
                    for i in 0..4 {
                        self.rotated(i as f32 * 90., 12., 12., || {
                            line(&[(3., 8.), (3., 3.), (8., 3.)])
                        });
                    }
                    bar(7., 7., 10., 2.);
                    bar(11., 8., 2., 9.);
                }
                Warning => {
                    line(&[(12., 2.), (22., 20.), (2., 20.), (12., 2.)]);
                    bar(10.9, 8., 2.2, 5.8);
                    bar(10.9, 15.3, 2.2, 2.2);
                }
                Window => {
                    ring(2., 4., 20., 16., 3.);
                    line(&[(2., 9.), (22., 9.)]);
                    line(&[(9., 9.), (9., 20.)]);
                }
                Shelf => {
                    line(&[(4., 6.), (17., 3.), (20., 8.)]);
                    line(&[(3., 11.), (20., 8.), (21., 18.), (4., 21.), (3., 11.)]);
                    line(&[(9., 14.), (15., 13.)]);
                }
                Identifier => {
                    line(&[(10., 3.), (6., 21.)]);
                    line(&[(18., 3.), (14., 21.)]);
                    line(&[(4., 9.), (21., 9.)]);
                    line(&[(3., 15.), (20., 15.)]);
                }
                Gear => {
                    ring(5., 5., 14., 14., 7.);
                    ring(9., 9., 6., 6., 3.);
                    for i in 0..8 {
                        let (a, b) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                        line(&[(12. + a * 7., 12. + b * 7.), (12. + a * 9.5, 12. + b * 9.5)])
                    }
                }
                Wifi => {
                    for i in 0..3 {
                        let d = 10. - i as f32 * 3.45;
                        arc(
                            0x200 + i as u32,
                            12. - d,
                            18. - d,
                            12. - d * 0.45,
                            18. - d * 1.45,
                            12. + d * 0.45,
                            18. - d * 1.45,
                            12. + d,
                            18. - d,
                        )
                    }
                    dot(12., 19.)
                }
                Bluetooth => line(&[
                    (5., 6.),
                    (17., 17.),
                    (11., 22.),
                    (11., 2.),
                    (17., 7.),
                    (5., 18.),
                ]),
                Sun => {
                    ring(7.5, 7.5, 9., 9., 4.5);
                    for i in 0..8 {
                        let (u, v) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                        line(&[(12. + u * 8., 12. + v * 8.), (12. + u * 10., 12. + v * 10.)])
                    }
                }
                Moon | Night => {
                    arc(0x203, 10., 3., -1., 5., 1., 22., 13., 21.);
                    arc(0x204, 13., 21., 17., 21., 20., 18., 21., 15.);
                    arc(0x205, 21., 15., 13., 17., 7., 10., 10., 3.);
                    if matches!(g, Night) {
                        bar(16., 3., 1.8, 7.);
                        bar(13.5, 5.5, 7., 1.8)
                    }
                }
                BellOff => {
                    line(&[(3., 3.), (21., 21.)]);
                    arc(0x206, 5., 9., 5., 15., 4., 14., 3., 17.);
                    line(&[(3., 17.), (14., 17.)]);
                    arc(0x207, 9., 4., 15., 1., 19., 5., 19., 13.);
                    arc(0x208, 10., 20., 11., 22., 13., 22., 14., 20.)
                }
                Airplane => line(&[
                    (10., 9.),
                    (11., 3.),
                    (13., 3.),
                    (14., 9.),
                    (22., 14.),
                    (22., 16.),
                    (14., 14.),
                    (14., 18.),
                    (16., 21.),
                    (8., 21.),
                    (10., 18.),
                    (10., 14.),
                    (2., 16.),
                    (2., 14.),
                    (10., 9.),
                ]),
                Volume | VolumeLow | Mute => {
                    line(&[
                        (3., 9.),
                        (7., 9.),
                        (12., 5.),
                        (12., 19.),
                        (7., 15.),
                        (3., 15.),
                        (3., 9.),
                    ]);
                    if matches!(g, Mute) {
                        line(&[(16., 9.), (22., 15.)]);
                        line(&[(22., 9.), (16., 15.)])
                    } else {
                        arc(0x209, 16., 9., 18., 11., 18., 13., 16., 15.);
                        if matches!(g, Volume) {
                            arc(0x20a, 19., 6., 23., 10., 23., 14., 19., 18.)
                        }
                    }
                }
                Left => line(&[(15., 5.), (8., 12.), (15., 19.)]),
                Plus => {
                    line(&[(12., 5.), (12., 19.)]);
                    line(&[(5., 12.), (19., 12.)])
                }
                Trash => {
                    line(&[(4., 6.), (20., 6.)]);
                    line(&[(9., 6.), (9., 3.), (15., 3.), (15., 6.)]);
                    line(&[(6., 6.), (7., 21.), (17., 21.), (18., 6.)]);
                    line(&[(10., 10.), (10., 17.)]);
                    line(&[(14., 10.), (14., 17.)])
                }
                Drive => {
                    ring(2., 13., 20., 7., 2.5);
                    line(&[(2., 15.), (6., 4.), (18., 4.), (22., 15.)]);
                    dot(17.5, 16.5)
                }
                Spacer => {
                    line(&[(4., 6.), (4., 18.)]);
                    line(&[(20., 6.), (20., 18.)]);
                    line(&[(10., 9.), (7., 12.), (10., 15.)]);
                    line(&[(14., 9.), (17., 12.), (14., 15.)]);
                    line(&[(7., 12.), (17., 12.)])
                }
                Divider => {
                    line(&[(12., 3.), (12., 21.)]);
                    ring(3., 8., 5., 8., 1.5);
                    ring(16., 8., 5., 8., 1.5)
                }
                Mic => {
                    ring(9., 2., 6., 12., 3.);
                    arc(0x20b, 5., 11., 5., 20., 19., 20., 19., 11.);
                    bar(11., 17., 2., 5.)
                }
                Headphones => {
                    arc(0x217, 3., 14., 3., -1., 21., -1., 21., 14.);
                    ring(3., 12., 5., 8., 2.);
                    ring(16., 12., 5., 8., 2.)
                }
                Ethernet => {
                    line(&[
                        (3., 5.),
                        (21., 5.),
                        (21., 17.),
                        (16., 17.),
                        (16., 20.),
                        (8., 20.),
                        (8., 17.),
                        (3., 17.),
                        (3., 5.),
                    ]);
                    for x in [7.5, 10.5, 13.5, 16.5] {
                        line(&[(x, 5.), (x, 9.)])
                    }
                }
                Display | DisplayOff => {
                    ring(2., 3., 20., 14., 3.);
                    if matches!(g, DisplayOff) {
                        line(&[(9., 7.), (15., 13.)])
                    }
                    bar(11., 17., 2., 4.);
                    bar(7., 20., 10., 2.)
                }
                Keyboard => {
                    ring(1.5, 5., 21., 14., 3.);
                    for i in 0..5 {
                        for j in 0..2 {
                            bar(4. + 3.5 * i as f32, 8. + 3.2 * j as f32, 1.9, 1.9)
                        }
                    }
                    bar(7., 15., 10., 1.7)
                }
                Network => {
                    ring(3., 3., 18., 18., 9.);
                    ring(8., 3., 8., 18., 4.);
                    bar(3., 11., 18., 2.)
                }
                Power => {
                    // An open ring with a stem through the gap at the top.
                    arc(0x20c, 7.2, 6.2, 1.2, 11.4, 4.6, 21., 12., 21.);
                    arc(0x20d, 16.8, 6.2, 22.8, 11.4, 19.4, 21., 12., 21.);
                    line(&[(12., 3.), (12., 11.5)])
                }
                Lock => {
                    ring(5., 10.5, 14., 10.5, 3.);
                    arc(0x20e, 8., 10.5, 8., 2.2, 16., 2.2, 16., 10.5);
                    dot(12., 15.7)
                }
                Restart => {
                    // Three quarters of a turn, ending in its arrowhead.
                    arc(0x20f, 19.4, 9.2, 16.6, 2.6, 6.4, 2.4, 4.2, 10.4);
                    arc(0x210, 4.2, 10.4, 2.4, 17.6, 9., 22.4, 15.4, 19.8);
                    arc(0x211, 15.4, 19.8, 18., 18.6, 19.6, 16.6, 20., 14.4);
                    line(&[(20.4, 3.8), (19.6, 9.4), (14.2, 8.6)])
                }
                SignOut => {
                    line(&[(10., 3.5), (5., 3.5), (5., 20.5), (10., 20.5)]);
                    line(&[(10.5, 12.), (20.5, 12.)]);
                    line(&[(16.5, 7.8), (20.7, 12.), (16.5, 16.2)])
                }
                Shield => {
                    line(&[(3.5, 6.), (12., 2.5), (20.5, 6.)]);
                    arc(0x212, 3.5, 6., 3.5, 15., 5., 18., 12., 22.);
                    arc(0x213, 20.5, 6., 20.5, 15., 19., 18., 12., 22.)
                }
                Battery => {
                    ring(2., 6., 18., 12., 3.);
                    bar(21., 10., 2., 4.);
                    bar(5., 9., 9., 6.)
                }
                Sliders => {
                    for (a, b) in [(7., 7.), (16., 16.)] {
                        bar(2., b - 1., a - 4., 2.);
                        bar(a + 2., b - 1., 20. - a, 2.);
                        ring(a - 2.5, b - 2.5, 5., 5., 2.5)
                    }
                }
                Grid => {
                    for a in [3., 14.] {
                        for b in [3., 14.] {
                            ring(a, b, 7., 7., 2.)
                        }
                    }
                }
                Folder | FolderOpen => {
                    line(&[
                        (3., 19.),
                        (3., 5.),
                        (9., 5.),
                        (12., 8.),
                        (20., 8.),
                        (20., 11.),
                    ]);
                    line(&[(3., 19.), (19., 19.), (22., 11.), (6., 11.), (3., 19.)])
                }
                File => {
                    line(&[
                        (5., 2.),
                        (14., 2.),
                        (20., 8.),
                        (20., 22.),
                        (5., 22.),
                        (5., 2.),
                    ]);
                    line(&[(14., 2.), (14., 8.), (20., 8.)]);
                    bar(8., 13., 9., 1.7);
                    bar(8., 16.5, 6., 1.7)
                }
                Image => {
                    ring(3., 3., 18., 18., 3.);
                    dot(9., 9.);
                    line(&[(4., 18.), (9., 13.), (12., 16.), (17., 11.), (21., 15.)])
                }
                Code => {
                    line(&[(7., 6.), (2., 12.), (7., 18.)]);
                    line(&[(17., 6.), (22., 12.), (17., 18.)]);
                    line(&[(14., 4.), (10., 20.)])
                }
                Terminal => {
                    ring(2., 4., 20., 16., 3.);
                    line(&[(6., 9.), (9., 12.), (6., 15.)]);
                    bar(12., 14., 6., 1.8)
                }
                Search => {
                    ring(3., 3., 14., 14., 7.);
                    line(&[(15., 15.), (21., 21.)])
                }
                Lasso => {
                    use Path::{Curve, Move};
                    if let Some(shape) = self.cached(0x214, || {
                        self.outline(
                            5.,
                            17.5,
                            &[
                                Curve(-1., 11.5, 4., 4., 12.5, 4.),
                                Curve(18., 4., 22., 7.4, 22., 11.5),
                                Curve(22., 16.1, 17.3, 19., 11.8, 19.),
                                Move(8.8, 16.1),
                                Curve(10.7, 16.3, 11.6, 18.2, 9.9, 19.2),
                                Curve(8.6, 20., 6.1, 19.4, 6.4, 17.8),
                                Curve(6.7, 15.8, 9.7, 16.1, 9.7, 18.4),
                                Curve(9.7, 19.9, 8.1, 21.4, 5.9, 21.5),
                            ],
                            false,
                        )
                    }) {
                        self.solid(&shape, n, 1., stroke);
                    }
                }
                Sparkles | Mark => {
                    line(&[
                        (10., 3.),
                        (12.5, 10.),
                        (19., 12.5),
                        (12.5, 15.),
                        (10., 22.),
                        (7.5, 15.),
                        (1., 12.5),
                        (7.5, 10.),
                        (10., 3.),
                    ]);
                    bar(18., 2., 2., 7.);
                    bar(15.5, 4.5, 7., 2.)
                }
                Play | Next | Prev => {
                    let rev = matches!(g, Prev);
                    let a = if rev { 19. } else { 5. };
                    let b = if rev { 6. } else { 18. };
                    if let Some(shape) = self.cached(if rev { 0x216 } else { 0x215 }, || {
                        self.outline(a, 4., &[Path::Line(b, 12.), Path::Line(a, 20.)], true)
                    }) {
                        self.solid(&shape, n, 1., 0.);
                    }
                    if !matches!(g, Play) {
                        bar(if rev { 4. } else { 18. }, 4., 2.4, 16.)
                    }
                }
                Pause => {
                    bar(5.5, 4., 4.8, 16.);
                    bar(14., 4., 4.8, 16.)
                }
                Copy => {
                    ring(8., 8., 13., 13., 3.);
                    line(&[(4., 15.), (3., 15.), (3., 3.), (15., 3.), (15., 4.)])
                }
                External => {
                    line(&[(10., 5.), (4., 5.), (4., 20.), (19., 20.), (19., 14.)]);
                    line(&[(11., 13.), (21., 3.), (14., 3.)]);
                    bar(20., 2., 2., 9.)
                }
                Pin => {
                    line(&[
                        (9., 6.),
                        (16., 2.),
                        (22., 8.),
                        (18., 15.),
                        (16., 19.),
                        (5., 8.),
                        (9., 6.),
                    ]);
                    line(&[(10., 14.), (3., 21.)])
                }
                Check => line(&[(4., 12.), (10., 18.), (20., 6.)]),
                Close => {
                    line(&[(5., 5.), (19., 19.)]);
                    line(&[(19., 5.), (5., 19.)])
                }
                Right => line(&[(9., 5.), (16., 12.), (9., 19.)]),
                More => {
                    for i in [5., 12., 19.] {
                        dot(i, 12.)
                    }
                }
                Command => {
                    for a in [3., 15.] {
                        for b in [3., 15.] {
                            ring(a, b, 6., 6., 3.)
                        }
                    }
                    ring(9., 9., 6., 6., 0.)
                }
                Clock => {
                    ring(3., 3., 18., 18., 9.);
                    line(&[(12., 6.), (12., 12.), (16., 14.)])
                }
                Return => {
                    line(&[(20., 5.), (20., 14.), (4., 14.), (9., 9.)]);
                    line(&[(4., 14.), (9., 19.)])
                }
                Hub => {
                    ring(1., 6., 22., 12., 6.);
                    line(&[(5., 10.), (7.5, 12.), (5., 14.)]);
                    for (a, b) in [(12., 4.), (15., 8.), (18., 4.)] {
                        bar(a - 0.8, 12. - b / 2., 1.6, b)
                    }
                }
                Camera => {
                    for a in [-1., 1.] {
                        for b in [-1., 1.] {
                            line(&[
                                (12. + a * 4., 12. + b * 9.),
                                (12. + a * 8., 12. + b * 9.),
                                (12. + a * 9., 12. + b * 8.),
                                (12. + a * 9., 12. + b * 4.),
                            ])
                        }
                    }
                    ring(7.5, 7.5, 9., 9., 4.5)
                }
                Wave => {
                    for (i, h) in [5., 12., 19., 10., 16., 8., 4.].iter().enumerate() {
                        bar(1. + i as f32 * 3.3, 12. - h / 2., 2.1, *h)
                    }
                }
                Stop => {
                    self.fill(6., 6., 12., 12., 2.4, n, 1.);
                }
                Pencil => {
                    line(&[
                        (4., 20.),
                        (5.5, 14.5),
                        (16.5, 3.5),
                        (20.5, 7.5),
                        (9.5, 18.5),
                        (4., 20.),
                    ]);
                    line(&[(14., 6.), (18., 10.)]);
                }
                Video => {
                    ring(2., 5., 14., 14., 3.);
                    line(&[(16., 10.), (22., 6.5), (22., 17.5), (16., 14.)]);
                }
            }
        })
    }
}

mod plates;
use plates::*;
use std::ops::Range;

type Stops = &'static [(f32, u32, f32)];
#[derive(Clone, Copy)]
enum Paint {
    Clear,
    Solid(u32),
    FacetEdge,
    Linear(f32, f32, Stops),
    Radial(f32, f32, f32, Stops),
}
enum Geometry {
    Figure(f32, f32, &'static [Path], bool),
    Rect(f32, f32, f32, f32, f32),
    Ellipse(f32, f32, f32, f32),
}
struct Plate(Geometry, Paint, Paint, f32, f32);
pub(super) const VIOLET_FINISH: [u32; 5] = [0x997bff, 0xd7cdff, 0xaaeeff, 0x5334b8, 0xffc8db];
// Finishes the suite tiles are painted with directly. Their stops never
// move, so each makes one brush that every pose and size shares.
const TILE_BODY: Stops = &[(0., 0x3a3a49, 1.), (0.46, 0x1c1b28, 1.), (1., 0x0c0c13, 1.)];
const TILE_LIGHT: Stops = &[
    (0., 0xffffff, 0.6),
    (0.55, 0xffffff, 0.2),
    (1., 0xffffff, 0.07),
];
const TILE_BOUNCE: Stops = &[(0., 0xd7cdff, 0.46), (1., 0xd7cdff, 0.)];
#[rustfmt::skip]
const WAVE: Stops = &[(0., 0xaaeeff, 1.), (0.24, 0xffffff, 1.), (0.5, 0xd7cdff, 1.), (0.78, 0x997bff, 1.), (1., 0x5334b8, 1.)];
const GLASS: Stops = &[(0., 0x4c4967, 1.), (0.5, 0x1d1b2e, 1.), (1., 0x0c0b15, 1.)];
const CAUSTIC: Stops = &[
    (0., 0x997bff, 0.62),
    (0.55, 0x997bff, 0.2),
    (1., 0x997bff, 0.),
];
#[rustfmt::skip]
const LOUPE: Stops = &[(0., 0xfffff8, 1.), (0.36, 0xfffaff, 1.), (0.7, 0xd7cdff, 1.), (1., 0x997bff, 1.)];
const BORE: Stops = &[
    (0., 0x05050a, 0.8),
    (0.5, 0x05050a, 0.3),
    (1., 0xd7cdff, 0.85),
];
impl Renderer {
    pub fn set_icon_accent(&self, accent: Accent) {
        let ramp = accent.ramp();
        let finish = match ramp.live {
            0x649ee8 => [0x649ee8, 0xcaf2ff, 0xe4ffff, 0x254992, 0xa2b1ff],
            0xe19a51 => [0xe19a51, 0xffe5b2, 0xfffded, 0x964521, 0xec8870],
            0x7862e3 => [0x7862e3, 0xded8ff, 0xb8faff, 0x373286, 0xfdb2cf],
            0xed85b5 => [0xed85b5, 0xffd6e6, 0xadf3ff, 0x903773, 0xd099ff],
            _ if accent == Accent::default() || ramp.live == 0x997bff => VIOLET_FINISH,
            _ => [ramp.live, ramp.pale, 0xaaeeff, ramp.deep, 0xffc8db],
        };
        self.finish.set(finish)
    }
}

pub(super) struct Cut(Shape, D2D_RECT_F);

pub(super) fn prewarm(renderer: &Renderer) -> Result<Vec<Cut>> {
    PLATES
        .iter()
        .map(|p| {
            let geometry = match p.0 {
                Geometry::Figure(x, y, path, closed) => renderer.figure(x, y, path, closed),
                Geometry::Rect(x, y, w, h, r) => {
                    renderer.geometry(&Outline::Round { x, y, w, h, r }, true)
                }
                Geometry::Ellipse(x, y, rx, ry) => unsafe {
                    Some(
                        renderer
                            .factory
                            .CreateEllipseGeometry(&D2D1_ELLIPSE {
                                point: pt(x, y),
                                radiusX: rx,
                                radiusY: ry,
                            })?
                            .cast()?,
                    )
                },
            }
            .ok_or_else(windows::core::Error::from_thread)?;
            let bounds = unsafe { geometry.GetBounds(None)? };
            Ok(Cut(Shape(geometry), bounds))
        })
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brand {
    GitHub,
    Gmail,
    Context7,
    Slack,
    Discord,
    Linear,
    Notion,
    Calendar,
    CustomMcp,
    Claude,
    Codex,
    OpenCode,
    Kiro,
    Cursor,
    T3Code,
    Orca,
}
impl From<AgentHarness> for Brand {
    fn from(h: AgentHarness) -> Self {
        match h {
            AgentHarness::Claude => Self::Claude,
            AgentHarness::Codex => Self::Codex,
            AgentHarness::OpenCode => Self::OpenCode,
            AgentHarness::Kiro => Self::Kiro,
            AgentHarness::Cursor => Self::Cursor,
        }
    }
}
impl From<Option<platform_win::preferences::ConnectorPreset>> for Brand {
    fn from(p: Option<platform_win::preferences::ConnectorPreset>) -> Self {
        use platform_win::preferences::ConnectorPreset::*;
        match p {
            Some(GitHub) => Self::GitHub,
            Some(Gmail) => Self::Gmail,
            Some(Context7) => Self::Context7,
            Some(Slack) => Self::Slack,
            Some(Discord) => Self::Discord,
            Some(Linear) => Self::Linear,
            Some(Notion) => Self::Notion,
            Some(Calendar) => Self::Calendar,
            None => Self::CustomMcp,
        }
    }
}
#[derive(Clone, Copy)]
pub enum Mark {
    FocusEye,
    Guard,
    OnDevice,
    Cloud,
    Quill,
    Dictation([f32; 5]),
    Ask(f32),
    Web(f32),
    Reply(f32),
    Recording { elapsed: f32, live: bool },
    Clip(f32),
    Ears(Option<f32>),
}
pub const REST_BANDS: [f32; 5] = [0.37, 0.76, 1.12, 0.64, 0.41];

/// The play target and its drawing share the same 9 px mono character advance.
pub fn clip_width(time: &str) -> f32 {
    (time.len() as f32 * 5.4 + 20.).max(44.)
}

impl Canvas<'_> {
    // Target-bound brushes are shared across all poses. Positions and opacity
    // move, while gradient stops and geometry stay fixed.
    fn optic_color(&self, n: u32) -> u32 {
        let palette = self.r.finish.get();
        match n {
            0x997bff => palette[0],
            0xd7cdff => palette[1],
            0xaaeeff => palette[2],
            0x5334b8 => palette[3],
            0xffc8db => palette[4],
            _ => n,
        }
    }
    fn optic_stops<'a>(
        &self,
        stops: Stops,
        mapped: &'a mut [(f32, u32, f32); 7],
    ) -> &'a [(f32, u32, f32)] {
        if self.r.finish.get() == VIOLET_FINISH {
            return stops;
        }
        for (s, &(t, n, a)) in mapped.iter_mut().zip(stops) {
            *s = (t, self.optic_color(n), a)
        }
        &mapped[..stops.len()]
    }
    fn prepare_optics(&self) {
        let finish = Some(self.r.finish.get());
        if self.res.borrow().optics_ready == finish {
            return;
        }
        let mut mapped = [(0., 0, 0.); 7];
        for p in PLATES {
            for paint in [p.1, p.2] {
                match paint {
                    Paint::Linear(_, _, stops) => {
                        self.linear_brush(
                            (0., 0.),
                            (1., 1.),
                            self.optic_stops(stops, &mut mapped),
                            1.,
                        );
                    }
                    Paint::Radial(_, _, _, stops) => {
                        self.radial_brush(
                            (0., 0.),
                            (1., 1.),
                            self.optic_stops(stops, &mut mapped),
                            1.,
                        );
                    }
                    _ => {}
                }
            }
        }
        self.res.borrow_mut().optics_ready = finish;
    }
    fn cut(&self, range: Range<usize>) {
        let mut mapped = [(0., 0, 0.); 7];
        for i in range {
            let Cut(shape, b) = &self.r.optics[i];
            let Plate(_, fill, edge, width, a) = PLATES[i];
            let (w, h) = ((b.right - b.left).max(0.01), (b.bottom - b.top).max(0.01));
            for (paint, stroke) in [(fill, 0.), (edge, width)] {
                match paint {
                    Paint::Clear => (),
                    Paint::FacetEdge => self.solid(shape, 0xfcf8ff, 0.4, stroke),
                    Paint::Solid(n) => self.solid(shape, self.optic_color(n), a, stroke),
                    Paint::Linear(x, y, s) => self.lit(
                        shape,
                        (b.left, b.top),
                        (b.left + x * w, b.top + y * h),
                        self.optic_stops(s, &mut mapped),
                        a,
                        stroke,
                    ),
                    Paint::Radial(x, y, r, s) => self.lit_radial(
                        shape,
                        (b.left + x * w, b.top + y * h),
                        (r * w, r * h),
                        self.optic_stops(s, &mut mapped),
                        a,
                    ),
                }
            }
        }
    }
    fn filament(&self, x: f32, y: f32, sy: f32, range: Range<usize>) {
        self.local(x, y, 1., || {
            self.stretch(0., 0., 1., sy.max(0.12), || self.cut(range))
        })
    }
    /// Sable's small tool icons. App artwork and provider marks retain their
    /// own silhouettes. The symbol stays the same when the finish changes.
    pub fn widget_icon(&self, glyph: Glyph, x: f32, y: f32, size: f32, p: Palette, lit: bool) {
        use Glyph::*;
        let accent = p.widget_accent;
        let ink = if p.contrast || !lit || p.light {
            WHITE
        } else {
            accent
        };
        let outline = p.widget_icons == FocusIcons::Outline;
        if outline || size < 16. {
            if lit {
                self.fill(x, y, size, size, self.pill(size), ink, 0.15);
                self.ring(x, y, size, size, self.pill(size), ink, 0.8, self.px);
            }
            let w = if size < 16. { size } else { size * 0.81 };
            return self.glyph(glyph, x + (size - w) / 2., y + (size - w) / 2., w, ink);
        }
        let dye = match glyph {
            Search | Window | Display | Wifi | Bluetooth | Network | Folder | FolderOpen => {
                0x419eff
            }
            Reply | Pin | Memory | Hub => 0xb88aff,
            Timer | Alarm | Clock | Sun | Memo | Night => 0xf8ab4c,
            Mic | Wave | Video | Volume | VolumeLow | Headphones => 0xf87791,
            Agents | TextScan | Shield | Image | Copy => 0x38cbb3,
            Shelf | Tray | Sliders | File | Drive => 0x7b94ff,
            _ => accent,
        };
        let hue = if p.widget_icons == FocusIcons::Accent || lit {
            accent
        } else {
            mix(dye, accent, 0.12)
        };
        let r = self.pill(size).min(size * 0.34);
        let unit = (size / 32.).max(self.px * 0.8);
        if p.contrast {
            if lit {
                self.fill(x, y, size, size, r, WHITE, 1.);
                self.glyph(glyph, x + size * 0.16, y + size * 0.16, size * 0.68, INK);
                return;
            }
            self.ring(
                x + unit,
                y + unit,
                size - 2. * unit,
                size - 2. * unit,
                r,
                WHITE,
                1.,
                unit * 1.6,
            );
            self.glyph(glyph, x + size * 0.16, y + size * 0.16, size * 0.68, WHITE);
            return;
        }
        if p.focus {
            self.fill(x, y, size, size, r, hue, if lit { 0.34 } else { 0.14 });
            self.ring(
                x,
                y,
                size,
                size,
                r,
                hue,
                if lit { 0.95 } else { 0.32 },
                unit,
            );
            let tone = if p.light {
                mix(hue, INK, 0.48)
            } else {
                mix(hue, WHITE, 0.36)
            };
            self.inked(false, || {
                self.glyph(glyph, x + size * 0.15, y + size * 0.15, size * 0.7, tone)
            });
            return;
        }
        // The opaque inlay owns its light even on pale glass. Keep the
        // reflected edge narrow so the centre reads at 18 logical pixels.
        self.inked(false, || {
            let cap = mix(hue, 0x171629, 0.32);
            let core = mix(hue, 0x12121c, 0.69);
            self.fill(x, y + unit * 0.85, size, size, r, 0x05060c, 0.4);
            self.linear(
                x,
                y,
                size,
                size,
                r,
                false,
                &[(0., cap, 1.), (0.55, core, 1.), (1., 0x10101b, 1.)],
            );
            self.ring(
                x,
                y,
                size,
                size,
                r,
                mix(hue, WHITE, 0.42),
                if lit { 1. } else { 0.58 },
                unit,
            );
            self.linear(
                x + r * 0.85,
                y,
                size - 1.7 * r,
                unit,
                0.,
                true,
                &[(0., WHITE, 0.), (0.34, WHITE, 0.94), (1., WHITE, 0.)],
            );
            if p.dither > 0. {
                self.dither_fade(
                    x + size * 0.13,
                    y + size * 0.60,
                    size * 0.74,
                    size * 0.30,
                    hue,
                    p.dither,
                );
            }
            let w = size * 0.69;
            let l = x + (size - w) / 2.;
            let t = y + (size - w) / 2.;
            self.glyph(glyph, l, t + unit * 0.85, w, mix(core, 0x00000a, 0.65));
            self.glyph(glyph, l, t, w, mix(hue, 0xffffff, 0.86));
        });
    }
    pub fn brand(&self, brand: Brand, x: f32, y: f32, size: f32) {
        let _scope = self.pale_scope(false);
        self.prepare_optics();
        self.local(x, y, size / 100., || {
            self.cut(BRAND_FRAME);
            self.cut(match brand {
                Brand::Claude => LOGO_CLAUDE,
                Brand::Codex => LOGO_CODEX,
                Brand::OpenCode => LOGO_OPENCODE,
                Brand::Kiro => LOGO_KIRO,
                Brand::Cursor => LOGO_CURSOR,
                Brand::T3Code => LOGO_T3CODE,
                Brand::Orca => LOGO_ORCA,
                Brand::GitHub => LOGO_GITHUB,
                Brand::Gmail => LOGO_GMAIL,
                Brand::Context7 => LOGO_CONTEXT7,
                Brand::Slack => LOGO_SLACK,
                Brand::Discord => LOGO_DISCORD,
                Brand::Linear => LOGO_LINEAR,
                Brand::Notion => LOGO_NOTION,
                Brand::Calendar => LOGO_CALENDAR,
                Brand::CustomMcp => LOGO_CUSTOMMCP,
            })
        })
    }
    /// Time is absent at rest or with reduced motion. Quiet suppresses the beacon aura.
    pub fn emblem(
        &self,
        state: AgentStatus,
        x: f32,
        y: f32,
        size: f32,
        time: Option<f32>,
        quiet: bool,
    ) {
        let _scope = self.pale_scope(false);
        self.prepare_optics();
        let micro = size <= 20.;
        self.local(x, y, size / 100., || match state {
            AgentStatus::Working => {
                self.cut(ORBIT_SOCKET);
                self.rotated(time.unwrap_or_default() * 360. / 2.9, 50., 50., || {
                    self.cut(ORBIT_VANE);
                    self.rotated(180., 50., 50., || self.cut(ORBIT_VANE));
                    self.cut(ORBIT_SPARK)
                });
            }
            AgentStatus::Waiting => {
                if !quiet {
                    self.fade(
                        0.22 + time.map_or(0., |t| 0.11 * (t * std::f32::consts::TAU / 3.6).sin()),
                        || self.cut(WAIT_HEAT),
                    )
                }
                self.cut(WAITING_RIM);
                self.cut(if micro { WAITING_MICRO } else { WAITING_SIGN })
            }
            AgentStatus::Completed => {
                if let Some(t) = time.filter(|t| *t < 0.78) {
                    self.fade(0.5 * (1. - t / 0.78), || self.cut(DONE_FLASH))
                }
                self.cut(COMPLETED_RIM);
                self.cut(if micro {
                    COMPLETED_MICRO
                } else {
                    COMPLETED_SIGN
                })
            }
            AgentStatus::Error => {
                self.cut(ERROR_RIM);
                self.cut(if micro { ERROR_MICRO } else { ERROR_SIGN })
            }
        })
    }
    pub fn mark(&self, mark: Mark, x: f32, y: f32, size: f32) {
        let light = self.is_pale();
        let _scope = self.pale_scope(false);
        self.prepare_optics();
        self.local(x, y, size / 100., || match mark {
            Mark::FocusEye => self.cut(FOCUS_EYE),
            Mark::Guard => self.cut(GUARD),
            Mark::OnDevice => self.cut(ON_DEVICE),
            Mark::Quill => self.cut(QUILL),
            Mark::Cloud => self.local(0., 15., 1., || {
                self.solid(&self.r.optics[CLOUD.start].0, 0x252040, 1., 9.);
                self.cut(CLOUD)
            }),
            Mark::Dictation(bands) => {
                self.cut(CAPSULE_PLATE);
                for (i, h) in bands.into_iter().enumerate() {
                    self.filament(22. + 14. * i as f32, 50., h, FILAMENT_PLATE)
                }
                self.cut(CAPSULE_LIP_PLATE)
            }
            Mark::Ask(q) => {
                self.cut(PRISM_GLOW_PLATE);
                for sign in [1., -1.] {
                    self.stretch(50., 50., sign, 1., || {
                        self.local(5. - 8. * q, 0., 1., || {
                            if light {
                                for i in PETALS_PLATE {
                                    self.solid(&self.r.optics[i].0, 0x5334b8, 1., 4.);
                                }
                            }
                            self.fade(0.65 + 0.33 * q, || self.cut(PETALS_PLATE))
                        })
                    })
                }
                self.cut(PRISM_PLATE);
                self.fade(0.44 + 0.5 * q, || {
                    self.local(0., 6. * q, 1., || self.cut(GLEAM_PLATE))
                })
            }
            Mark::Web(angle) => {
                self.cut(ORBIT_PLATE);
                self.rotated(-26., 50., 50., || self.cut(ORBIT_BACK_PLATE));
                self.cut(SPHERE_PLATE);
                self.rotated(19., 50., 50., || self.cut(MERIDIANS_PLATE));
                self.rotated(angle, 50., 50., || self.cut(RADAR_PLATE));
                self.rotated(-26., 50., 50., || self.cut(ORBIT_FRONT_PLATE));
                self.cut(POLAR_GLINT_PLATE)
            }
            Mark::Reply(q) => {
                let pulse = (q * std::f32::consts::PI).sin();
                self.fade(0.41 + 0.54 * pulse, || self.cut(HALO_PLATE));
                self.cut(JEWEL_PLATE);
                self.fade(0.12 + 0.6 * pulse, || {
                    self.local(-14. + 23. * q, 0., 1., || self.cut(CAUSTIC_PLATE))
                });
                self.cut(CROWN_PLATE)
            }
            Mark::Recording { elapsed, live } => {
                let lock = if live {
                    (1. - elapsed * 2.8).max(0.)
                } else {
                    0.
                };
                let breath = if live {
                    (elapsed * std::f32::consts::PI).sin()
                } else {
                    0.
                };
                self.cut(BARREL_PLATE);
                for i in 0..60 {
                    self.rotated(i as f32 * 6., 50., 50., || {
                        self.cut(if i % 5 == 0 {
                            MINUTE_PLATE
                        } else {
                            SECOND_PLATE
                        })
                    })
                }
                self.cut(SHUTTER_PLATE);
                for i in 0..6 {
                    self.rotated(i as f32 * 60., 50., 50., || {
                        self.rotated(-5. * lock + 1.55 * breath, 50., 13.6, || {
                            self.cut(BLADE_PLATE)
                        })
                    })
                }
                self.cut(BEVEL_PLATE);
                self.fade(0.89 + 0.1 * breath, || self.cut(TALLY_PLATE));
                self.rotated(
                    if live { (elapsed % 60.) * 6. } else { 84. },
                    50.,
                    50.,
                    || self.cut(SWEEP_PLATE),
                );
                self.cut(ARC_PLATE)
            }
            Mark::Clip(amp) => {
                self.cut(FRAME_PLATE);
                self.cut(BRACKET_PLATE);
                self.rotated(180., 50., 50., || self.cut(BRACKET_PLATE));
                self.fade(0.42 + 0.56 * amp, || self.cut(BLOOM_PLATE));
                self.local(25., 23., 0.54, || self.cut(PLAY_PLATE));
                self.cut(FILM_LIP_PLATE)
            }
            Mark::Ears(time) => {
                for (i, rest) in REST_BANDS.into_iter().enumerate() {
                    let m = i as f32;
                    let h = time.map_or(rest, |t| {
                        0.78 + 0.36 * (m * 1.4 + t * 6.4).sin() + 0.28 * (t * 8. + m * 0.8).sin()
                    });
                    if light {
                        self.fill(
                            9. + m * 17.,
                            50. - 27. * h - 1.,
                            12.,
                            54. * h + 2.,
                            6.,
                            0x5334b8,
                            1.,
                        )
                    }
                    self.filament(15. + 17. * m, 50., h, BAND_PLATE)
                }
            }
        })
    }
    /// Right-aligned, variable-width tabular timecode, with one glint per hover.
    pub fn clip_mark(&self, right: f32, y: f32, time: &str, scale: f32, sheen: f32) {
        let _scope = self.pale_scope(false);
        self.prepare_optics();
        let width = clip_width(time);
        self.local(right - width * scale, y, scale, || {
            self.stretch(0., 0., width / 44., 1., || self.cut(BADGE_PLATE));
            self.local(3.3, 2.5, 0.09, || {
                self.cut(RUBY_PLATE);
                self.cut(PLAY_PLATE.end - 1..PLAY_PLATE.end)
            });
            self.text(time, 15., 7., width - 16., 9., 2, 0xfff8ff);
            if sheen > 0. && sheen < 1. {
                self.fade((sheen * std::f32::consts::PI).sin(), || {
                    self.local((width - 20.) * sheen, 0., 1., || self.cut(SHEEN_PLATE))
                })
            }
        })
    }
    pub fn taskbar_sync(&self, x: f32, y: f32, size: f32) {
        let _scope = self.pale_scope(false);
        self.prepare_optics();
        self.local(x, y, size / 100., || {
            self.cut(SYNC_ARC);
            self.rotated(180., 50., 50., || self.cut(SYNC_ARC));
            self.cut(SYNC_ROW)
        })
    }
    pub fn timepiece(&self, x: f32, y: f32, size: f32, move_left: Option<bool>) {
        let _scope = self.pale_scope(false);
        self.prepare_optics();
        self.local(x, y, size / 100., || {
            if let Some(left) = move_left {
                self.local(if left { 25. } else { 0. }, 12.5, 0.75, || self.cut(DIAL));
                self.local(if left { -36. } else { 36. }, 0., 1., || {
                    self.rotated(if left { 0. } else { 180. }, 50., 50., || self.cut(SIDE))
                })
            } else {
                self.cut(DIAL)
            }
        })
    }
    pub fn weather(&self, sky: WeatherSky, x: f32, y: f32, size: f32, amp: f32, t: f32) {
        self.weather_mark(sky, x, y, size, amp, t, 0.)
    }
    /// The same optics at instrument and card sizes. Keep the weather
    /// colours fixed. The metal rim and reflected sky pick up the accent.
    pub fn weather_mark(
        &self,
        sky: WeatherSky,
        x: f32,
        y: f32,
        size: f32,
        amp: f32,
        t: f32,
        dither: f32,
    ) {
        use WeatherSky::*;
        let paper = self.is_pale();
        let _scope = self.pale_scope(false);
        self.prepare_optics();
        self.local(x, y, size / 100., || {
            let amp = amp.clamp(0., 1.);
            let drift = (t * 3.).sin() * amp;
            let edge = |part: Range<usize>, color, width| {
                if paper {
                    self.solid(&self.r.optics[part.start].0, color, 0.68, width);
                }
            };
            // Stagger the points inside the shaded half of the plate. The
            // clear strip above them keeps the highlight legible at 17 px.
            let grain = |cx: f32, bottom: f32, rows: &[i32], ink| {
                if dither > 0. {
                    for (row, &count) in rows.iter().enumerate() {
                        let y = bottom - row as f32 * 7.;
                        for col in 0..count {
                            let x = cx + (2 * col + 1 - count) as f32 * 3.75;
                            self.dot(x, y, 2.65 - row as f32 * 0.45, ink, dither * 0.86);
                        }
                    }
                }
            };
            let sun = || {
                self.glow(
                    50.,
                    50.,
                    49.,
                    49.,
                    0xff9f26,
                    if paper { 0.13 } else { 0.36 },
                );
                for i in 0..12 {
                    self.rotated(30. * i as f32 + amp * 15. + drift * 4., 50., 50., || {
                        let ray = || {
                            edge(RAY, 0xae5009, 3.8);
                            self.cut(RAY);
                        };
                        if i % 2 == 0 {
                            ray()
                        } else {
                            self.stretch(50., 19., 0.83, 0.62, ray)
                        }
                    });
                }
                edge(SUN, 0xb64b06, 6.);
                self.cut(SUN);
                self.circle(50., 50., 23., 23., 0xfff4bd, 0.7, 1.2);
                grain(50., 67., &[4, 5, 6, 5], 0x913600);
            };
            let moon = || {
                self.rotated(-7. * amp, 50., 50., || {
                    edge(CRESCENT, 0x393277, 6.);
                    self.cut(CRESCENT);
                    grain(44., 80., &[3, 4, 5, 4], 0x202456);
                });
                let star = || {
                    edge(STAR, 0x48448b, 5.);
                    self.cut(STAR);
                };
                self.local(69., 25., 1. + drift * 0.13, star);
                self.local(85., 42., 0.52, star);
            };
            match sky {
                ClearDay => sun(),
                ClearNight => moon(),
                _ => {
                    let (a, b, k) = match sky {
                        PartlyCloudy => {
                            self.local(33., 2., 0.64, sun);
                            (1., 33., 0.89)
                        }
                        PartlyCloudyNight => {
                            self.local(30., -1., 0.69, moon);
                            (1., 33., 0.89)
                        }
                        Cloudy => {
                            self.local(27., 8., 0.71, || self.cut(CLOUD));
                            (0., 26., 0.92)
                        }
                        _ => (3., -1., 0.94),
                    };
                    self.local(a + drift * 2., b, k, || {
                        self.solid(
                            &self.r.optics[CLOUD.start].0,
                            0x243151,
                            if paper { 0.7 } else { 0.46 },
                            5.8,
                        );
                        self.cut(CLOUD);
                        grain(50., 55., &[9, 10, 9, 6], 0x1c3064);
                    });
                    match sky {
                        Rain => {
                            for (i, x) in [27., 50., 73.].into_iter().enumerate() {
                                self.local(
                                    x,
                                    79. + (i % 2) as f32 * 6.
                                        + amp * 2. * (5. * t + i as f32).sin(),
                                    1.,
                                    || {
                                        edge(DROP, 0x144d93, 5.5);
                                        self.cut(DROP);
                                    },
                                );
                            }
                        }
                        Storm => self.local(0., drift * 2., 1., || {
                            self.solid(&self.r.optics[BOLT.start].0, 0x713512, 0.76, 5.5);
                            self.cut(BOLT);
                        }),
                        Snow => {
                            // Three flakes at three distances. Each sinks and
                            // turns by its own size.
                            for (x, y, near) in [(26., 75., 0.84), (53., 85., 1.), (78., 74., 0.7)]
                            {
                                self.local(x, y + drift * 3. * near, near, || {
                                    if paper {
                                        for i in 0..3 {
                                            self.rotated(i as f32 * 60. + amp * 25., 0., 0., || {
                                                edge(CRYSTAL, 0x31568f, 3.5);
                                            })
                                        }
                                    }
                                    for i in 0..3 {
                                        self.rotated(i as f32 * 60. + amp * 25., 0., 0., || {
                                            self.cut(CRYSTAL)
                                        })
                                    }
                                })
                            }
                        }
                        Fog => {
                            let mist = || {
                                edge(MIST, 0x364665, 4.5);
                                self.cut(MIST);
                            };
                            // Sheets that thin as they fall away below.
                            self.local(7. + drift * 6., 67., 1., mist);
                            self.fade(0.86, || self.local(27. - drift * 6., 80., 0.86, mist));
                            self.fade(0.66, || self.local(17. + drift * 4., 92., 0.6, mist));
                        }
                        _ => {}
                    }
                }
            }
        })
    }
    pub fn suite(&self, i: usize, x: f32, y: f32, w: f32) {
        self.suite_pose(i, x, y, w, 0., 0., 1.)
    }
    /// The tile under every suite glyph: one obsidian body lit from the
    /// upper left. Its edge catches that light and, opposite it, a little
    /// of the accent, so no bright ring runs all the way round.
    fn housing(&self) {
        let Cut(shape, _) = &self.r.optics[HOUSING_PLATE.start];
        let mut mapped = [(0., 0, 0.); 7];
        self.lit_radial(shape, (34., 2.), (98., 106.), TILE_BODY, 1.);
        self.cut(HOUSING_PLATE.end - 1..HOUSING_PLATE.end);
        self.lit_radial_edge(shape, (36., 0.), (110., 60.), TILE_LIGHT, 1., 1.5);
        self.lit_radial_edge(
            shape,
            (78., 100.),
            (50., 32.),
            self.optic_stops(TILE_BOUNCE, &mut mapped),
            1.,
            1.5,
        )
    }
    pub fn suite_pose(&self, i: usize, x: f32, y: f32, w: f32, amp: f32, t: f32, level: f32) {
        let _scope = self.pale_scope(false);
        self.prepare_optics();
        self.local(x, y, w / 100., || {
            self.housing();
            // Each tool keeps one silhouette of its own: bars, a frame, a
            // ring on a handle, a toothed wheel. Only Dictate is all accent.
            self.local(8., 8., 0.84, || match i {
                0 => {
                    // Five bars cut from one sheet of light. Each is drawn at
                    // its own height, so its caps stay round.
                    let mut bars = [(0., 0., 0., 0.); 5];
                    for (m, bar) in bars.iter_mut().enumerate() {
                        let m = m as f32;
                        let h = 58.
                            * (0.38
                                + (0.87 - 0.4 * (m - 2.).abs()) * (0.82 + 0.18 * amp)
                                + amp * 0.36 * (t * 8.1 - m * 1.2).sin())
                            .clamp(0.24, 1.55);
                        *bar = (13. + m * 16., 50. - h / 2., 10., h)
                    }
                    let mut mapped = [(0., 0, 0.); 7];
                    self.bars(
                        &bars,
                        5.,
                        (40., 8.),
                        (60., 110.),
                        self.optic_stops(WAVE, &mut mapped),
                        1.,
                    );
                    for (left, top, ..) in bars {
                        self.local(left + 5., top + 24.2, 1., || {
                            self.cut(RIBBON_PLATE.end - 1..RIBBON_PLATE.end)
                        })
                    }
                }
                1 => {
                    for j in 0..4 {
                        self.rotated(90. * j as f32, 50., 50., || {
                            self.local(amp * 5.7, amp * 5.7, 1., || {
                                self.cut(ARM_PLATE.start..ARM_PLATE.start + 1)
                            })
                        })
                    }
                    // A shutter button in the frame. The lens belongs to Search.
                    self.stretch(50., 50., 1.28, 1.28, || {
                        self.cut(FOCUS_PLATE.end - 1..FOCUS_PLATE.end)
                    });
                    // The glint keeps its travel, at the size of the button.
                    self.fade(0.3 + amp * 0.72, || {
                        self.local(9. * amp, -1.3 * amp, 1., || {
                            self.stretch(44., 42., 0.62, 0.62, || self.cut(GLINT_PLATE))
                        })
                    })
                }
                2 => self.rotated(-12. * amp, 47., 47., || {
                    let mut mapped = [(0., 0, 0.); 7];
                    self.cut(LENS_PLATE.start..LENS_PLATE.start + 2);
                    // Clear glass in one bold ring, so the loupe reads by its
                    // outline. The accent pools where the glass focuses it.
                    self.disc_radial(42., 42., 30., 30., (33., 29.), (46., 46.), GLASS, 1.);
                    self.disc_radial(
                        42.,
                        42.,
                        27.,
                        27.,
                        (55., 57.),
                        (27., 24.),
                        self.optic_stops(CAUSTIC, &mut mapped),
                        1.,
                    );
                    self.circle_linear(
                        42.,
                        42.,
                        30.,
                        30.,
                        (22., 14.),
                        (60., 72.),
                        self.optic_stops(LOUPE, &mut mapped),
                        8.5,
                    );
                    self.cut(LENS_PLATE.end - 1..LENS_PLATE.end);
                    self.local(12. * amp, -10. * amp, 1., || self.cut(REFLECTION_PLATE))
                }),
                3 => self.rotated(45. * amp, 50., 50., || {
                    for j in 0..8 {
                        self.rotated(45. * j as f32, 50., 50., || self.cut(TOOTH_PLATE))
                    }
                    self.cut(GEAR_PLATE.start..GEAR_PLATE.start + 1);
                    // One bore through plain metal: shaded under its upper
                    // lip, lit along the lower one.
                    let mut mapped = [(0., 0, 0.); 7];
                    self.disc(50., 50., 15., 15., 0x0d0c16, 1.);
                    self.circle_linear(
                        50.,
                        50.,
                        15.,
                        15.,
                        (50., 35.),
                        (50., 65.),
                        self.optic_stops(BORE, &mut mapped),
                        2.2,
                    )
                }),
                4 => {
                    self.cut(DRIVE_PLATE);
                    self.fade(0.6 + amp * (0.1 + 0.32 * (t * 7.).sin()), || {
                        self.cut(LED_PLATE)
                    });
                    for (m, n) in SIGNAL_PLATE.enumerate() {
                        self.fade(0.83 + amp * 0.17 * (t * 9. - m as f32 * 1.4).sin(), || {
                            self.cut(n..n + 1)
                        })
                    }
                    self.cut(SLOT_PLATE)
                }
                5 => {
                    self.cut(SPEAKER_PLATE);
                    if level <= 0. {
                        self.line(65., 38., 86., 62., 6., 0xff9eac, 1.);
                        self.line(86., 38., 65., 62., 6., 0xff9eac, 1.);
                    } else {
                        for (m, n) in SOUND_PLATE.enumerate() {
                            let m = m as f32;
                            let shift =
                                (m + 1.) * (amp * (1.5 + 1.5 * (t * 5.).sin()) - 3. * (1. - level));
                            self.fade(
                                if m == 1. && level < 0.4 {
                                    0.24
                                } else {
                                    0.9 + amp * 0.1 * (t * 5. - m).sin()
                                },
                                || self.local(shift, 0., 1., || self.cut(n..n + 1)),
                            )
                        }
                    }
                }
                6 => {
                    self.cut(ALBUM_PLATE);
                    for j in 0..5 {
                        let m = j as f32;
                        let n = EQUALIZER_PLATE.start + j % 2;
                        self.filament(
                            27. + m * 11.5,
                            53.,
                            0.7 + 0.27 * (m * 2.1).sin() + amp * 0.24 * (9. * t - m * 1.7).sin(),
                            n..n + 1,
                        )
                    }
                }
                _ => self.mark(Mark::Clip(amp), 7., 7., 86.),
            })
        })
    }
}
#[test]
fn suite_tiles_differ_and_carry_no_bright_ring() {
    let (r, _) = headless(64, 64).unwrap();
    let paint = |i: usize, amp: f32| {
        r.snapshot(64., 64., 1., |c| c.suite_pose(i, 0., 0., 64., amp, 0., 1.))
            .unwrap()
            .pixels
    };
    let rest: Vec<_> = (0..4).map(|i| paint(i, 0.)).collect();
    for (i, tile) in rest.iter().enumerate() {
        // A pose repeats exactly, hover still moves the glyph, and no two
        // tools share a picture.
        assert!(*tile == paint(i, 0.) && *tile != paint(i, 1.), "{i}");
        assert!(rest[i + 1..].iter().all(|other| other != tile), "{i}");
        // The edge is lit where the light falls, along the top. Half way
        // down either side it stays dark, where a ring would be bright.
        let light =
            |x: usize, y: usize| tile[(y * 64 + x) * 4..][..3].iter().copied().max().unwrap();
        let top = (0..3).map(|y| light(22, y)).max().unwrap();
        let right = (61..64).map(|x| light(x, 30)).max().unwrap();
        let left = (0..3).map(|x| light(x, 46)).max().unwrap();
        assert!(
            top > 80 && right < 56 && left < 56,
            "{i}: {top} {right} {left}"
        )
    }
    // Every tile follows the accent, the parts painted here included.
    r.set_icon_accent(Accent::from_rgb(0xed85b5));
    for (i, tile) in rest.iter().enumerate() {
        assert!(*tile != paint(i, 0.), "{i}")
    }
}
