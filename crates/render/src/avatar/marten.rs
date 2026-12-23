//! The 200-unit Marten plate, in back-to-front order. Closed paths stay
//! in model space so turning an ear or breathing never rebuilds geometry.
use super::*;
use Part::*;

#[derive(Clone, Copy)]
enum Part {
    Tail,
    Silk,
    Tip,
    TipLight,
    Underside,
    TailLight,
    Bust,
    Bib,
    BibLight,
    Lobe,
    Inner,
    EarLight,
    Hood,
    Brow,
    Cheeks,
    Mask,
    LeftBrow,
    RightBrow,
    Muzzle,
    Nose,
    Crown,
    Brush,
    Tuft,
    BrushLight,
}

impl Part {
    #[rustfmt::skip]
    fn shape(self, c: &Canvas) -> Option<Shape> {
        c.cached(self as u32, || {
            let (x, y, path): (f32, f32, &[Path]) = match self {
                Tail => (44., 145., &[
                    Curve(59., 184., 116., 192., 155., 169.),
                    Curve(202., 141., 191., 82., 170., 47.),
                    Curve(171., 73., 158., 83., 146., 95.),
                    Curve(132., 110., 136., 131., 116., 144.),
                    Curve(96., 157., 62., 153., 44., 145.),
                ]),
                Silk => (170., 47., &[
                    Curve(166., 88., 125., 92., 137., 133.),
                    Curve(143., 112., 165., 116., 181., 85.),
                    Curve(178.333, 69., 174.667, 56.333, 170., 47.),
                ]),
                Tip => (170., 47., &[
                    Curve(188., 107., 146., 113., 135., 141.),
                    Curve(161., 128., 178., 131., 187., 108.),
                    Curve(187., 84., 179., 61., 170., 47.),
                ]),
                TipLight => (171., 51., &[
                    Curve(182., 96., 151., 108., 139., 123.),
                    Curve(147., 104., 174., 95., 171., 51.),
                ]),
                Underside => (185., 90., &[
                    Curve(187., 156., 125., 177., 70., 166.),
                    Curve(119., 190., 194., 163., 185., 90.),
                ]),
                TailLight => (181., 126., &[
                    Curve(166., 164., 134., 177., 97., 178.),
                    Curve(141.667, 178., 169.667, 160.667, 181., 126.),
                ]),
                Bust => (48., 93., &[
                    Curve(28., 123., 34., 153., 58., 166.),
                    Curve(74.667, 176., 93.667, 174.333, 115., 161.),
                    Curve(140., 147., 144., 121., 116., 96.),
                ]),
                Bib => (43., 105., &[
                    Curve(44., 145., 58., 159., 97., 168.),
                    Curve(79., 140., 121., 137., 122., 99.),
                ]),
                BibLight => (43., 115., &[
                    Curve(50., 143., 71., 148., 85., 151.),
                    Curve(57., 147., 47., 135., 43., 115.),
                ]),
                Lobe => (-12., 19., &[
                    Curve(-22., 10., -23., -6., -13., -16.),
                    Curve(-3., -26., 15., -22., 21., -3.),
                    Line(14., 13.),
                ]),
                Inner => (-11., 10., &[
                    Curve(-15.667, -1.333, -14., -8.667, -6., -12.),
                    Curve(1.333, -14.667, 7.333, -11.667, 12., -3.),
                ]),
                EarLight => (-12., 8., &[
                    Curve(-14., -2., -12., -8., -6., -10.),
                    Curve(0., -12., 5.333, -10., 10., -4.),
                    Curve(2., -9., -5., 4., -12., 8.),
                ]),
                Hood => (18., 89., &[
                    Curve(18., 65., 33., 36., 61., 31.),
                    Curve(84., 26., 108., 34., 120., 50.),
                    Curve(131., 64., 135., 80., 132., 95.),
                    Curve(128., 112., 95., 135., 73., 135.),
                    Curve(53., 135., 22., 113., 18., 89.),
                ]),
                Brow => (21., 86., &[
                    Curve(33., 48., 54., 43., 67., 43.),
                    Curve(52., 42., 46., 42., 33., 54.),
                    Curve(54., 23., 107., 26., 122., 57.),
                    Curve(98., 33., 65., 39., 57., 63.),
                    Curve(42.333, 60.333, 30.333, 68., 21., 86.),
                ]),
                Cheeks => (19., 89., &[
                    Curve(28., 105., 45., 109., 57., 103.),
                    Curve(68., 96., 79., 97., 91., 105.),
                    Curve(104., 111., 126., 100., 133., 87.),
                    Curve(131., 108., 100., 136., 73., 136.),
                    Curve(55., 135., 20., 113., 19., 89.),
                ]),
                Mask => (22., 80., &[
                    Curve(23., 66., 40., 59., 51., 63.),
                    Curve(60., 66., 68., 75., 73., 75.),
                    Curve(79., 75., 88., 64., 99., 63.),
                    Curve(119., 61., 129., 73., 128., 86.),
                    Curve(124., 102., 107., 109., 91., 102.),
                    Curve(78., 96., 71., 95., 58., 101.),
                    Curve(40., 108., 19., 98., 22., 80.),
                ]),
                LeftBrow => (25., 73., &[
                    Curve(35., 55., 49.667, 54.333, 69., 71.),
                    Curve(50., 59., 34., 61., 25., 73.),
                ]),
                RightBrow => (79., 70., &[
                    Curve(94.333, 56., 108.333, 55., 121., 67.),
                    Curve(108., 59., 96., 60., 79., 70.),
                ]),
                Muzzle => (52., 106., &[
                    Curve(66., 94.667, 80., 95., 94., 107.),
                    Curve(103., 117., 89., 130., 73., 130.),
                    Curve(53., 129., 44., 114., 52., 106.),
                ]),
                Nose => (64., 108., &[
                    Curve(63., 103., 83., 103., 82., 108.),
                    Curve(81., 113., 75., 116., 73., 116.),
                    Curve(70., 116., 64., 112., 64., 108.),
                ]),
                Crown => (47., 38., &[
                    Curve(61.667, 30., 77.333, 29., 94., 35.),
                    Curve(74., 32.333, 58.333, 33.333, 47., 38.),
                ]),
                Brush => (39., 139., &[
                    Curve(66., 171., 111., 165., 135., 140.),
                    Curve(149., 126., 160., 106., 184., 100.),
                    Curve(159., 113., 168., 149., 137., 169.),
                    Curve(95., 196., 50., 178., 39., 139.),
                ]),
                Tuft => (43., 146., &[
                    Curve(87., 184., 135., 149., 153., 126.),
                    Curve(166., 110., 179., 105., 184., 100.),
                    Curve(144., 124., 163., 149., 128., 168.),
                    Curve(111., 177., 64., 181., 43., 146.),
                ]),
                BrushLight => (42., 145., &[
                    Curve(78., 176., 119., 163., 143., 132.),
                    Curve(123., 165., 74., 184., 42., 145.),
                ]),
            };
            c.outline(x, y, path, true)
        })
    }
}

type Stops<'a> = &'a [(f32, u32, f32)];
type Point = (f32, f32);

impl Canvas<'_> {
    pub(super) fn marten(
        &self,
        e: Expression,
        t: f32,
        level: f32,
        hue: u32,
        pale: bool,
        size: f32,
        turn: f32,
    ) {
        let listen = e.listening;
        let think = e.thinking;
        let speak = e.speaking;
        let voice = speak * level;
        let harmonic = voice * (0.8 + 0.2 * (TAU * 2.4 * t).sin());
        let change = e.change();
        // Up to the size of a voice view a gleam is thinner than a pixel, and
        // several side by side turn to grain. The rim is one whole pixel there
        // and keeps to the coat's own colours.
        let small = size <= 26.;
        let fine = size > 80.;
        let width = if fine {
            (200. / size * 0.72).max(2.4)
        } else {
            (200. / size).min(8.)
        };
        let deep = mix(hue, 0x120928, 0.31);
        let shade = mix(hue, 0x090817, 0.76);
        let lit = mix(hue, 0xffffff, 0.39);
        let pearl = mix(hue, 0xfffaf5, 0.77);
        let cool = mix(hue, 0x95efff, 0.77);
        let warm = mix(hue, 0xffb998, 0.72);
        let rim = if fine {
            [
                (0., 0xfaf6ff, 1.),
                (0.14, 0xe0f9ff, 1.),
                (0.28, cool, 1.),
                (0.45, deep, 1.),
                (0.64, hue, 1.),
                (0.82, warm, 1.),
                (1., 0xfff0d8, 1.),
            ]
        } else {
            [
                (0., pearl, 1.),
                (0.14, pearl, 1.),
                (0.28, lit, 1.),
                (0.45, deep, 1.),
                (0.64, deep, 1.),
                (0.82, hue, 1.),
                (1., pearl, 1.),
            ]
        };
        let ivory = [
            (0., 0xffffff, 1.),
            (0.34, 0xfffaf3, 1.),
            (0.78, pearl, 1.),
            (1., lit, 1.),
        ];
        let silk = [
            (0., deep, 1.),
            (0.36, hue, 1.),
            (0.68, lit, 1.),
            (0.92, pearl, 1.),
            (1., 0xfff9ef, 1.),
        ];
        let tip = [
            (0., 0xfff7e5, 1.),
            (0.22, warm, 1.),
            (0.48, hue, 1.),
            (0.82, shade, 1.),
            (1., 0x151526, 1.),
        ];
        let gleam = [
            (0., cool, 0.),
            (0.29, pearl, 0.85),
            (0.48, 0xffffff, 1.),
            (0.78, 0xfff1da, 0.76),
            (1., warm, 0.),
        ];
        let fill = |part: Part, from, to, stops: Stops, opacity| {
            if let Some(shape) = part.shape(self) {
                self.lit(&shape, from, to, stops, opacity, 0.);
            }
        };
        let edge = |shape: &Shape, from: Point, to: Point| {
            self.lit(shape, from, to, &rim, 1., width);
            if voice > 0. {
                self.solid(shape, 0xffe9c5, 0.62 * harmonic, width);
            }
        };
        let cadence = (t * TAU / 3.2).sin();
        let plume =
            5.8 * cadence * (1. - 0.44 * think) + 9. * voice + listen * 5. * level - 8. * turn;
        let lift = (t * TAU / 2.1).sin();
        let tilt = (9. + 4. * lift) * listen + 6. * think * (t * TAU / 2.8).sin() - 4. * turn
            + 2.2 * cadence
            + 3. * voice;
        let head_pose = |paint: &dyn Fn()| {
            self.rotated(tilt, 74., 112., || {
                self.local(
                    0.,
                    6. * voice + 6. * turn - 2.8 * lift - 4. * listen * level + 3. * change,
                    1.,
                    paint,
                )
            })
        };
        let ears = |paint: &dyn Fn()| {
            let ear = |x, y, side, angle| {
                self.local(x, y, 1., || {
                    self.stretch(0., 0., side, 1., || self.rotated(angle, 0., 0., paint))
                })
            };
            // Both flick back as the face changes, the near one further.
            ear(
                37.,
                45. - 2. * cadence + 3. * change,
                1.,
                -9. + 5. * lift - 13. * change,
            );
            // The ear facing the waveform lifts and turns independently of RMS.
            ear(
                112. + 3. * listen,
                44. - 10. * listen + 3. * change,
                -1.,
                -9. - listen * (22. + 9. * cadence + 7. * level) - 6. * think - 21. * change,
            );
        };
        if pale {
            // Put the keyline behind the entire silhouette. A dark stroke on
            // the lower edge of the head would cut through the ivory bib.
            let key = |part: Part| {
                if let Some(shape) = part.shape(self) {
                    self.solid(&shape, 0x110f1a, 0.94, width + (400. / size).max(3.));
                }
            };
            self.rotated(plume, 117., 155., || key(Tail));
            key(Bust);
            head_pose(&|| {
                ears(&|| key(Lobe));
                key(Hood);
            });
        }
        self.rotated(plume, 117., 155., || {
            if let Some(tail) = Tail.shape(self) {
                self.lit(
                    &tail,
                    (77., 68.),
                    (150., 172.),
                    &[
                        (0., 0xfffaf2, 1.),
                        (0.18, pearl, 1.),
                        (0.36, hue, 1.),
                        (0.52, deep, 1.),
                        (0.73, shade, 1.),
                        (0.9, 0x15131f, 1.),
                        (1., 0x36384c, 1.),
                    ],
                    1.,
                    0.,
                );
                edge(&tail, (44., 47.), (155., 182.));
            }
            fill(Silk, (141., 128.), (175., 55.), &silk, 1.);
            fill(Tip, (182., 47.), (141., 141.), &tip, 1.);
            fill(TipLight, (152., 51.), (163., 123.), &ivory, 0.88);
            if fine {
                fill(Underside, (173., 90.), (84., 173.), &tip, 0.84);
                fill(TailLight, (97., 126.), (176., 150.), &gleam, 1.);
            }
            let pulse = 0.11 + listen * (0.1 + 0.42 * level) + 0.72 * harmonic;
            self.glow(169., 83., 25., 35., hue, pulse);
            self.glow(171., 72., 11., 18., 0xfff4da, 0.62 * pulse);
        });
        if let Some(body) = Bust.shape(self) {
            self.lit_radial(
                &body,
                (71., 108.),
                (78., 63.),
                &[
                    (0., 0x595d78, 1.),
                    (0.25, 0x303349, 1.),
                    (0.57, 0x131421, 1.),
                    (0.79, 0x080812, 1.),
                    (0.93, shade, 1.),
                    (1., deep, 1.),
                ],
                1.,
            );
            edge(&body, (36., 93.), (114., 173.));
        }
        fill(
            Bib,
            (73., 99.),
            (102., 167.),
            &[
                (0., 0xb3b0be, 1.),
                (0.32, 0xfff9e9, 1.),
                (0.62, pearl, 1.),
                (0.87, lit, 1.),
                (1., deep, 1.),
            ],
            1.,
        );
        if !small {
            fill(BibLight, (43., 115.), (85., 151.), &ivory, 0.7);
        }
        head_pose(&|| {
            ears(&|| {
                if let Some(lobe) = Lobe.shape(self) {
                    self.lit_radial(
                        &lobe,
                        (2., 5.),
                        (28., 28.),
                        &[
                            (0., 0x0b0b12, 1.),
                            (0.48, 0x1b1b25, 1.),
                            (0.72, 0x535263, 1.),
                            (0.86, 0xa0a0b2, 1.),
                            (1., 0xefebf2, 1.),
                        ],
                        1.,
                    );
                    edge(&lobe, (-20., -21.), (13., 19.));
                }
                if let Some(inner) = Inner.shape(self) {
                    self.solid(&inner, shade, 1., 0.);
                }
                fill(EarLight, (-12., 7.), (7., -10.), &silk, 0.87);
            });
            if let Some(head) = Hood.shape(self) {
                self.lit(
                    &head,
                    (52., 32.),
                    (90., 135.),
                    &[
                        (0., 0x858698, 1.),
                        (0.19, 0x474958, 1.),
                        (0.39, 0x2b2a37, 1.),
                        (0.76, 0x14131e, 1.),
                        (0.94, 0x0b0a13, 1.),
                        (1., shade, 1.),
                    ],
                    1.,
                    0.,
                );
                edge(&head, (18., 30.), (107., 135.));
                if think > 0. {
                    let x = -52. + 235. * (t / 2.8).fract();
                    self.lit(
                        &head,
                        (x, 60.),
                        (x + 54., 81.),
                        &[
                            (0., pearl, 0.),
                            (0.45, 0xfff6e6, 0.38),
                            (0.6, cool, 0.19),
                            (1., lit, 0.),
                        ],
                        think,
                        0.,
                    );
                }
            }
            fill(
                Brow,
                (56., 30.),
                (69., 83.),
                &[(0., 0xffffff, 0.33), (0.34, 0xe3f0ff, 0.1), (1., cool, 0.)],
                1.,
            );
            fill(Cheeks, (55., 87.), (80., 136.), &ivory, 1.);
            if let Some(mask) = Mask.shape(self) {
                self.lit_radial(
                    &mask,
                    (68., 83.),
                    (68., 28.),
                    &[(0., 0x191824, 1.), (0.75, 0x090913, 1.), (1., 0x211e2d, 1.)],
                    0.7,
                );
            }
            if !small {
                fill(LeftBrow, (25., 60.), (69., 66.), &gleam, 0.37);
                fill(RightBrow, (79., 60.), (121., 66.), &gleam, 0.37);
                fill(Crown, (47., 32.), (91., 36.), &gleam, 1.);
            }
            fill(Muzzle, (63., 98.), (78., 130.), &ivory, 1.);
            if let Some(nose) = Nose.shape(self) {
                self.solid(&nose, 0x15131d, 1., 0.);
                if !small {
                    self.disc(71., 107.4, 3.4, 1.1, 0xa7a4af, 1.);
                }
            }
            let open = lids(change) * (1. + 0.1 * listen - 0.21 * think);
            for x in [48., 98.] {
                let x = x + (73. - x) * 0.09 * think + 2. * listen;
                let y = 84. - 4. * think - 1.6 * listen;
                let r = if small { 10. } else { 7.8 };
                let h = (if small { 12. } else { 10. }) * open;
                self.glow(x, y, 17., 16., hue, (0.36 + 0.45 * voice) * open);
                self.disc_radial(
                    x,
                    y,
                    r,
                    h,
                    (x - 2., y - h * 0.45),
                    (r * 1.6, h * 1.65),
                    &[
                        (0., 0xfffaf3, 1.),
                        (0.46, pearl, 1.),
                        (0.87, lit, 1.),
                        (1., hue, 1.),
                    ],
                    1.,
                );
                self.disc(
                    x - 1.9,
                    y - 3.3 * open,
                    3.1 + voice,
                    3.1 * open,
                    0xffffff,
                    1.,
                );
            }
        });
        if let Some(brush) = Brush.shape(self) {
            self.lit_radial(
                &brush,
                (85., 107.),
                (128., 71.),
                &[
                    (0., 0x666979, 1.),
                    (0.31, 0x353847, 1.),
                    (0.59, 0x1c1e28, 1.),
                    (0.9, 0x0b0b13, 1.),
                    (1., 0x22222d, 1.),
                ],
                1.,
            );
        }
        fill(Tuft, (170., 100.), (60., 177.), &tip, 1.);
        if fine {
            fill(BrushLight, (42., 132.), (137., 145.), &gleam, 1.);
        }
    }
}
