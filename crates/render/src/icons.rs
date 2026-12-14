use super::*;
#[derive(Clone, Copy)]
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
    Mic,
    Display,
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
}
impl Canvas<'_> {
    /// A cut ruby play mark, shared by the Shelf and Search duration badges.
    pub fn clip_mark(&self, x: f32, y: f32, height: f32) {
        use Path::*;
        self.local(x, y, height / 8., || {
            self.path_gradient(
                -2.25,
                -3.7,
                &[
                    Line(3.4, -0.55),
                    Curve(3.9, -0.28, 3.9, 0.28, 3.4, 0.55),
                    Line(-2.25, 3.7),
                    Curve(-2.85, 4.04, -3.25, 3.75, -3.25, 3.1),
                    Line(-3.25, -3.1),
                    Curve(-3.25, -3.75, -2.85, -4.04, -2.25, -3.7),
                ],
                (-2., -4.),
                (0., 4.),
                &[(0., 0xffadb0, 1.), (0.45, 0xff5064, 1.), (1., 0xe51d40, 1.)],
                0.,
            );
            self.shape(
                -3.,
                -3.3,
                &[Line(-1.5, 0.), Line(-3., 3.3)],
                0xffd3cc,
                0.55,
                0.,
            )
        })
    }

    pub fn glyph(&self, g: Glyph, x: f32, y: f32, size: f32, n: u32) {
        use Glyph::*;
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
            let arc = |a, b, c, d, e, f, h, i| unsafe {
                let Ok(path) = self.r.factory.CreatePathGeometry() else {
                    return;
                };
                let Ok(s) = path.Open() else { return };
                s.BeginFigure(pt(a, b), D2D1_FIGURE_BEGIN_HOLLOW);
                s.AddBezier(&D2D1_BEZIER_SEGMENT {
                    point1: pt(c, d),
                    point2: pt(e, f),
                    point3: pt(h, i),
                });
                s.EndFigure(D2D1_FIGURE_END_OPEN);
                if s.Close().is_ok() {
                    self.rt
                        .DrawGeometry(&path, self.ink(n, 1.), stroke, &self.r.pen)
                }
            };
            let ring = |a, b, w, h, r| self.ring(a, b, w, h, r, n, 1., stroke);
            let dot = |a, b| self.dot(a, b, 1.45, n, 1.);
            let bar = |a, b, w, h| self.fill(a, b, w, h, 0.95, n, 1.);
            match g {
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
                    arc(10., 3., -1., 5., 1., 22., 13., 21.);
                    arc(13., 21., 17., 21., 20., 18., 21., 15.);
                    arc(21., 15., 13., 17., 7., 10., 10., 3.);
                    if matches!(g, Night) {
                        bar(16., 3., 1.8, 7.);
                        bar(13.5, 5.5, 7., 1.8)
                    }
                }
                BellOff => {
                    line(&[(3., 3.), (21., 21.)]);
                    arc(5., 9., 5., 15., 4., 14., 3., 17.);
                    line(&[(3., 17.), (14., 17.)]);
                    arc(9., 4., 15., 1., 19., 5., 19., 13.);
                    arc(10., 20., 11., 22., 13., 22., 14., 20.)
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
                        arc(16., 9., 18., 11., 18., 13., 16., 15.);
                        if matches!(g, Volume) {
                            arc(19., 6., 23., 10., 23., 14., 19., 18.)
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
                    arc(5., 11., 5., 20., 19., 20., 19., 11.);
                    bar(11., 17., 2., 5.)
                }
                Display => {
                    ring(2., 3., 20., 14., 3.);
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
                Shield => {
                    line(&[(3.5, 6.), (12., 2.5), (20.5, 6.)]);
                    arc(3.5, 6., 3.5, 15., 5., 18., 12., 22.);
                    arc(20.5, 6., 20.5, 15., 19., 18., 12., 22.)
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
                    self.shape(a, 4., &[Path::Line(b, 12.), Path::Line(a, 20.)], n, 1., 0.);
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
                    dot(7., 12.);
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
    pub fn suite(&self, i: usize, x: f32, y: f32, w: f32) {
        // These four vector emblems have no animated internal details. Raster
        // once at 2x maximum lift with a margin for the soft shadow.
        if let Some(cell) = self.r.suite.get(i) {
            let img = cell.get_or_init(|| {
                let mut pixels = vec![0; 192 * 192 * 4];
                let ok = self
                    .r
                    .raster(
                        192,
                        192,
                        2.,
                        |c| c.suite_vector(i, 10., 10., 76.),
                        &mut pixels,
                    )
                    .is_ok();
                Image {
                    pixels,
                    width: if ok { 192 } else { 0 },
                    height: 192,
                }
            });
            if img.width != 0 {
                let pad = w * 10. / 76.;
                self.image(img, x - pad, y - pad, w + 2. * pad, w + 2. * pad);
                return;
            }
        }
        self.suite_vector(i, x, y, w);
    }
    fn suite_vector(&self, i: usize, x: f32, y: f32, w: f32) {
        let (tint, edge, g) = (
            0x62626b,
            PEARL,
            [
                Glyph::Wave,
                Glyph::Camera,
                Glyph::Search,
                Glyph::Gear,
                Glyph::Hub,
            ][i],
        );
        let r = w * 0.27;
        self.shadow(x + 1., y + 1., w - 2., w - 2., r, w * 0.13);
        self.linear(
            x,
            y,
            w,
            w,
            r,
            false,
            &[
                (0., edge, 0.84),
                (0.38, 0x4b4d57, 1.),
                (0.72, 0x23232a, 1.),
                (1., tint, 0.64),
            ],
        );
        let d = w * 0.024;
        self.linear(
            x + d,
            y + d,
            w - 2. * d,
            w - 2. * d,
            r - d,
            false,
            &[(0., 0x292a36, 1.), (0.4, 0x101017, 1.), (1., 0x09090e, 1.)],
        );
        self.glow(x + w * 0.51, y + w * 0.64, w * 0.5, w * 0.39, tint, 0.78);
        self.glow(x + w * 0.39, y + w * 0.26, w * 0.36, w * 0.24, edge, 0.16);
        self.rim(x + r, y + d, w - 2. * r);
        self.glyph(g, x + w * 0.16, y + w * 0.19, w * 0.68, 0x0c0d18);
        self.glyph(g, x + w * 0.16, y + w * 0.16, w * 0.68, 0xf6f6ff);
    }
}
