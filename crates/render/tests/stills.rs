//! Pictures of every drawing primitive in every style, for review.
//!
//! `SABLE_STILLS=<dir> cargo test -p render --test stills -- --ignored`
//!
//! Each sheet is drawn at 100% and enlarged without smoothing, since that is
//! where a mark off the pixel grid or a line too thin shows first.
use render::*;

const STYLES: [InterfaceStyle; 3] = [
    InterfaceStyle::Sable,
    InterfaceStyle::Dither,
    InterfaceStyle::Focus,
];
const HUE: u32 = VIOLET;

/// The palette of a surface in one style and material, as the shell makes it.
fn skin(style: InterfaceStyle, material: Material) -> Palette {
    let prefs = Preferences {
        interface_style: style,
        ..Default::default()
    };
    let look = Look {
        material,
        ..Default::default()
    };
    Palette::for_preferences(look, true, &prefs, HUE)
}
fn magnified(image: &Image, k: usize) -> Image {
    let (w, h) = (image.width as usize, image.height as usize);
    let mut pixels = Vec::with_capacity(w * h * k * k * 4);
    for y in 0..h * k {
        for x in 0..w * k {
            let at = (y / k * w + x / k) * 4;
            pixels.extend_from_slice(&image.pixels[at..at + 4])
        }
    }
    Image {
        width: (w * k) as u32,
        height: (h * k) as u32,
        pixels,
    }
}
/// Draw a sheet at `scale`, enlarge it `k` times and save it. Without a
/// folder to save to, the drawing still runs.
fn sheet(name: &str, (w, h): (f32, f32), scale: f32, k: usize, draw: impl FnOnce(&Canvas)) {
    let (r, _) = headless(16, 16).unwrap();
    let image = r
        .snapshot(w, h, scale, |c| {
            c.fill(0., 0., w, h, 0., 0x0b0c0e, 1.);
            draw(c)
        })
        .unwrap();
    if let Some(dir) = std::env::var_os("SABLE_STILLS") {
        let dir = std::path::Path::new(&dir);
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(name), encode_png(&magnified(&image, k)).unwrap()).unwrap()
    }
}

#[test]
#[ignore = "Writes review stills"]
fn prints() {
    for (name, scale, k) in [("prints-100.png", 1., 3), ("prints-200.png", 2., 1)] {
        sheet(name, (640., 60. * 6. + 8.), scale, k, |c| {
            for (row, pattern) in DitherPattern::ALL.iter().enumerate() {
                let _print = c.pattern_scope(*pattern);
                let y = 6. + row as f32 * 60.;
                c.dither_fade(6., y, 150., 18., HUE, 0.9);
                c.halftone(6., y + 22., 150., 28., HUE, 0.9);
                for (i, pitch) in [4., 6., 8., 12.].into_iter().enumerate() {
                    let cell = c.grid(pitch);
                    let size = ((84. / cell) as usize, (48. / cell) as usize);
                    let x = 166. + i as f32 * 90.;
                    c.print(x, y, size, pitch, 1., |i, j| {
                        let (u, v) = (i as f32 / size.0 as f32, j as f32 / size.1 as f32);
                        Tone::new(u * 1.1 * (1. - 0.3 * v), 0xd8dae6)
                    })
                }
                c.shelf_light(
                    Strip {
                        left: 530.,
                        right: 636.,
                        foot: y + 18.,
                        height: 15.,
                    },
                    *pattern,
                    (WHITE, HUE),
                    1.,
                    |x| {
                        let near = (1. - ((x - 583.) / 34.).powi(2)).max(0.);
                        Shine {
                            level: 0.26 + 0.7 * near,
                            accent: near,
                        }
                    },
                );
                c.matrix_text("14:37°", 532., y + 26., 21., WHITE, None);
            }
        })
    }
}
/// The figures, and the face that stands in for them at 100%.
#[test]
#[ignore = "Writes review stills"]
fn figures() {
    for (name, scale, k) in [("figures-100.png", 1., 4), ("figures-200.png", 2., 2)] {
        sheet(name, (330., 176.), scale, k, |c| {
            for (row, pattern) in [DitherPattern::Dots, DitherPattern::Bayer]
                .into_iter()
                .enumerate()
            {
                let _print = c.pattern_scope(pattern);
                let y = 6. + row as f32 * 60.;
                c.matrix_text("0123456789", 6., y, 21., WHITE, None);
                c.matrix_text("14:07  -12°C 73%", 6., y + 28., 21., WHITE, None);
            }
            c.text("Wed 23", 6., 140., 60., 13.5, 1, WHITE);
            c.matrix_text("9:04", 60., 135., 10., WHITE, None);
            c.text("AM", 90., 140., 40., 11., 1, WHITE);
            c.text("9:04", 130., 140., 60., 13.5, 1 | TABULAR, WHITE);
            c.matrix_text("4h 34m", 6., 154., 21., WHITE, None);
            c.matrix_text("5.4h", 160., 154., 21., WHITE, None)
        })
    }
}
/// The six sheets everything is looked at on: each style on black and on a
/// pale sheet.
fn skins() -> Vec<(Palette, u32)> {
    [
        (Material::PitchObsidian, 0x060607),
        (Material::LightLiquidGlass, 0xe9ebf1),
    ]
    .into_iter()
    .flat_map(|(material, back)| STYLES.map(|style| (skin(style, material), back)))
    .collect()
}
/// The accent as the shell gives it to a sheet: the deeper step on a pale one.
fn hue(p: Palette) -> u32 {
    if p.light {
        0x5b45c9
    } else {
        HUE
    }
}
/// One row for each sheet, `tall` units high.
fn rows(name: &str, wide: f32, tall: f32, scale: f32, k: usize, draw: impl Fn(&Canvas, Palette)) {
    let skins = skins();
    sheet(name, (wide, tall * skins.len() as f32), scale, k, |c| {
        for (row, (p, back)) in skins.iter().enumerate() {
            let y = row as f32 * tall;
            let _print = c.pattern_scope(p.pattern);
            c.fill(0., y, wide, tall, 0., *back, 1.);
            c.local(0., y, 1., || c.inked(p.light, || draw(c, *p)))
        }
    })
}
#[test]
#[ignore = "Writes review stills"]
fn gauges() {
    for (name, scale, k) in [("gauges-100.png", 1., 2), ("gauges-200.png", 2., 1)] {
        rows(name, 900., 124., scale, k, |c, p| {
            let hue = hue(p);
            for (i, (value, done)) in [(0.02, 0.), (0.36, 0.), (0.83, 0.), (1., 0.45), (1., 1.)]
                .into_iter()
                .enumerate()
            {
                let ring = RingGauge {
                    x: 60. + i as f32 * 116.,
                    y: 62.,
                    r: 42.,
                    width: 6.,
                    value,
                    done,
                };
                c.ring_gauge(ring, Some(1.3), hue, p);
                if done == 0. {
                    let t = ["2", "36", "83"][i];
                    c.text_center(t, ring.x - 30., 62., 60., 24., 1 | TABULAR, WHITE)
                }
            }
            let small = RingGauge {
                x: 600.,
                y: 24.,
                r: 11.,
                width: 3.,
                value: 0.62,
                done: 0.,
            };
            c.ring_gauge(small, Some(0.4), hue, p);
            let done = RingGauge {
                x: 640.,
                value: 1.,
                done: 1.,
                ..small
            };
            c.ring_gauge(done, None, hue, p);
            c.tick_gauge((584., 50., 300., 14.), 0.38, Some(0.9), hue, p);
            c.tick_gauge((670., 18., 120., 10.), 0.8, None, hue, p);
            let week = [0.4, 0.75, 0.2, 0.9, 0.55, 0., 0.];
            c.bar_gauge((584., 78., 120., 36.), &week, Some(3), hue, p);
            let load: Vec<f32> = (0..40)
                .map(|i| 0.45 + 0.3 * (i as f32 * 0.5).sin() + 0.2 * (i as f32 * 1.31).cos())
                .collect();
            c.trace((724., 78., 160., 36.), &load, Some(0.3), hue, p)
        })
    }
}
#[test]
#[ignore = "Writes review stills"]
fn spheres() {
    for (name, scale, k) in [("spheres-100.png", 1., 2), ("spheres-200.png", 2., 1)] {
        rows(name, 1100., 186., scale, k, |c, p| {
            let large = Sphere {
                state: SphereState::Rest,
                level: 0.,
                from: None,
            };
            c.sphere((6., 8.), 160., large, Some(3.2), hue(p), p);
            for (i, state) in SphereState::ALL.into_iter().enumerate() {
                let s = Sphere {
                    state,
                    level: 0.6,
                    from: None,
                };
                let x = 184. + i as f32 * 130.;
                c.sphere((x, 8.), 96., s, Some(1.4), hue(p), p);
                c.sphere((x, 150.), 18., s, Some(1.4), hue(p), p);
                c.sphere((x + 24., 146.), 26., s, Some(1.4), hue(p), p);
                c.sphere((x + 56., 136.), 44., s, None, hue(p), p)
            }
        })
    }
}
#[test]
#[ignore = "Writes review stills"]
fn grains_and_clocks() {
    for (name, scale, k) in [("grains-100.png", 1., 2), ("grains-200.png", 2., 1)] {
        rows(name, 960., 132., scale, k, |c, p| {
            let hue = hue(p);
            let (old, new) = ([0.5, 0.25, 0.1, 0.08, 0.07], [0.2, 0.3, 0.35, 0.15]);
            for (i, t) in [0., 0.35, 0.7, 1.].into_iter().enumerate() {
                let ring = GrainRing {
                    x: 62. + i as f32 * 122.,
                    y: 66.,
                    outer: 54.,
                    inner: 28.,
                    shares: &new,
                    from: Some((&old, t)),
                    lit: (i == 3).then_some(2),
                };
                c.grain_ring(ring, hue, p)
            }
            for (i, r) in [54., 26., 14.].into_iter().enumerate() {
                let dial = Dial {
                    x: [556., 646., 694.][i],
                    y: 66.,
                    r,
                    time: 10. * 3600. + 9. * 60. + 36.,
                    seconds: i == 0,
                };
                c.dial(dial, hue, p)
            }
            c.flip("12:47", None, (724., 12.), 48., hue, p);
            c.flip("12:48", Some(("12:47", 0.3)), (724., 72.), 48., hue, p);
            c.flip("09", Some(("10", 0.7)), (890., 40.), 48., hue, p);
        })
    }
}
/// A pointer that crosses an empty sheet and stops, eight moments of it.
/// The last two rows are the typed print and the cells.
#[test]
#[ignore = "Writes review stills"]
fn film_field() {
    let (wide, tall) = (226., 116.);
    let looks = [
        (
            InterfaceStyle::Sable,
            Material::PitchObsidian,
            DitherPattern::Dots,
        ),
        (
            InterfaceStyle::Dither,
            Material::PitchObsidian,
            DitherPattern::Dots,
        ),
        (
            InterfaceStyle::Dither,
            Material::PitchObsidian,
            DitherPattern::Glyphs,
        ),
        (
            InterfaceStyle::Dither,
            Material::PitchObsidian,
            DitherPattern::Cells,
        ),
        (
            InterfaceStyle::Sable,
            Material::LightLiquidGlass,
            DitherPattern::Dots,
        ),
        (
            InterfaceStyle::Dither,
            Material::LightLiquidGlass,
            DitherPattern::Glyphs,
        ),
    ];
    sheet("film-field-100.png", (wide * 4., tall * 6.), 1., 2, |c| {
        for (row, (style, material, pattern)) in looks.into_iter().enumerate() {
            let p = skin(style, material);
            let _print = c.pattern_scope(pattern);
            let mut field = LightField::default();
            for n in 0..64 {
                let t = (n as f32 / 40.).min(1.);
                let at = (20. + 170. * t, 60. + 34. * (t * 5.).sin());
                field.step((wide - 6., tall - 6.), Some(at), 1. / 60., Motion::Full);
                if n % 16 == 15 {
                    let (x, y) = ((n / 16) as f32 * wide + 3., row as f32 * tall + 3.);
                    let back = if p.light { 0xd5d8e0 } else { 0x08090a };
                    c.fill(x, y, wide - 6., tall - 6., 10., back, 1.);
                    c.inked(p.light, || c.light_field(&field, (x, y), hue(p), p))
                }
            }
        }
    })
}
/// One card answering a success, eight moments of it.
#[test]
#[ignore = "Writes review stills"]
fn film_ripple() {
    rows("film-ripple-100.png", 8. * 122., 72., 1., 2, |c, p| {
        for n in 0..8 {
            let (x, y) = (4. + n as f32 * 122., 4.);
            let area = (x, y, 114., 64.);
            c.fill(x, y, 114., 64., 12., WHITE, 0.07);
            c.text("Saved", x + 34., y + 32., 70., 14., 1, WHITE);
            c.dot(x + 18., y + 32., 6., hue(p), 1.);
            c.success_ripple(
                (x + 18., y + 32.),
                area,
                12.,
                n as f32 / 8. + 0.06,
                hue(p),
                p,
            )
        }
    })
}
/// One view giving way to the next, in each change a surface can make.
#[test]
#[ignore = "Writes review stills"]
fn film_views() {
    for (name, scale, k) in [("film-views-100.png", 1., 2), ("film-views-200.png", 2., 1)] {
        let changes = [
            (InterfaceStyle::Sable, ViewChange::Morph),
            (InterfaceStyle::Dither, ViewChange::Points),
            (InterfaceStyle::Focus, ViewChange::Fade),
            (InterfaceStyle::Sable, ViewChange::Points),
        ];
        sheet(name, (960., 4. * 192.), scale, k, |c| {
            for (row, (style, kind)) in changes.into_iter().enumerate() {
                let p = skin(style, Material::PitchObsidian);
                for n in 0..10 {
                    let t = n as f32 / 9.;
                    let (x, y) = (
                        4. + (n % 5) as f32 * 192.,
                        row as f32 * 192. + 4. + (n / 5) as f32 * 96.,
                    );
                    let area = (x, y, 184., 88.);
                    c.fill(x, y, 184., 88., 14., 0x17181b, 1.);
                    let old = |c: &Canvas| {
                        c.fill(x + 12., y + 12., 40., 40., 10., 0xd86a44, 1.);
                        c.text("Afterglow", x + 62., y + 24., 110., 15., 1, WHITE);
                        c.text("Kora, Daylight EP", x + 62., y + 43., 110., 12., 0, DIM);
                        c.fill(x + 12., y + 68., 160., 3., 1.5, WHITE, 0.3)
                    };
                    let new = |c: &Canvas| {
                        c.text("24°", x + 12., y + 32., 80., 34., 1, WHITE);
                        c.text("Clear until nine", x + 12., y + 66., 120., 12., 0, DIM);
                        c.weather(WeatherSky::ClearDay, x + 128., y + 14., 40., 1., 1.)
                    };
                    c.view_change(kind, area, t, old, new, HUE, p)
                }
            }
        })
    }
}
#[test]
#[ignore = "Writes review stills"]
fn film_words() {
    rows("film-words-100.png", 8. * 92., 40., 1., 3, |c, p| {
        for n in 0..8 {
            let phase = (n > 0).then_some(n as f32 * 0.2 + 0.1);
            let at = (8. + n as f32 * 92., 20.);
            c.passing_text("Transcribing", at, 88., (13., 1), phase, hue(p), p)
        }
    })
}
/// A group of controls with the lozenge at rest, held, and on its way.
#[test]
#[ignore = "Writes review stills"]
fn lozenges() {
    for (name, scale, k) in [("lozenges-100.png", 1., 3), ("lozenges-200.png", 2., 2)] {
        rows(name, 620., 58., scale, k, |c, p| {
            let hue = hue(p);
            let group = |x: f32, at: f32, press: f32, pull: f32| {
                let (y, w, h, r) = (11., 196., 36., 12.);
                let _own = c.pale_scope(p.light);
                c.fill(x, y, w, h, r, WHITE, 0.055);
                let one = (w - 8.) / 3.;
                let l = Lozenge {
                    x: x + 4. + at * one,
                    y: y + 4.,
                    w: one,
                    h: h - 8.,
                    r: concentric(r, 4.),
                    press,
                    pull: (pull, 0.),
                };
                c.lozenge(l, hue, p);
                for (i, word) in ["Day", "Week", "Month"].into_iter().enumerate() {
                    let near = (1. - (at - i as f32).abs()).max(0.);
                    let left = x + 4. + i as f32 * one;
                    c.fade(0.72 + 0.28 * near, || {
                        c.text_center(word, left, y + h / 2., one, 13., 1, WHITE)
                    })
                }
            };
            group(8., 0., 0., 0.);
            group(212., 1., 1., 0.);
            group(416., 1.4, 0., 1600.)
        })
    }
}
/// Every material in every style over a dark, a middle and a white desktop
/// of one flat colour, which the compositor's blur leaves as it is.
#[test]
#[ignore = "Writes review stills"]
fn materials() {
    let (wide, tall) = (212., 118.);
    for (name, desk) in [("dark", 0x12141b), ("grey", 0x808080), ("white", 0xf6f4ef)] {
        for (tag, scale, k) in [("100", 1., 2), ("200", 2., 1)] {
            let name = format!("materials-{name}-{tag}.png");
            sheet(&name, (wide * 6., tall * 3.), scale, k, |c| {
                c.fill(0., 0., wide * 6., tall * 3., 0., desk, 1.);
                for (row, style) in STYLES.into_iter().enumerate() {
                    for (col, &material) in Material::ALL.iter().enumerate() {
                        let p = skin(style, material);
                        let at = (col as f32 * wide + 12., row as f32 * tall + 10.);
                        under_glass(c, (at.0, at.1, 188., 92.), desk, p);
                        worded(c, at, p)
                    }
                }
            })
        }
    }
}
/// What the compositor puts behind a glass on a desktop of one colour, on a
/// canvas of its own so the sheet can clear what lies under it.
fn under_glass(c: &Canvas, (x, y, w, h): (f32, f32, f32, f32), desk: u32, p: Palette) {
    c.sheet(x, y, w, h, 16., Palette { glass: false, ..p }, 18.);
    let seen = if p.glass {
        accent::toned(desk, p.tone)
    } else {
        desk
    };
    if let Some(s) = c.round(x, y, w, h, 16.) {
        c.solid(&s, seen, 1., 0.);
        c.keyline(&s, p);
        c.material(&s, (x, y, w, h), p);
        c.material_edge(&s, (x, y, w, h), p)
    }
}
/// Words, a chosen row and a lozenge on a sheet at `(x, y)`.
fn worded(c: &Canvas, (x, y): (f32, f32), p: Palette) {
    let _print = c.pattern_scope(p.pattern);
    c.inked(p.light, || {
        c.text("Title", x + 14., y + 18., 90., 14., 1, WHITE);
        c.text(
            "Second line",
            x + 104.,
            y + 18.,
            80.,
            12.,
            0,
            p.secondary_ink(),
        );
        c.selection(x + 6., y + 32., 176., 24., 10., HUE, p);
        c.text("Chosen row", x + 14., y + 44., 120., 13., 1, WHITE)
    });
    let l = Lozenge {
        x: x + 6.,
        y: y + 62.,
        w: 84.,
        h: 24.,
        r: 10.,
        ..Default::default()
    };
    c.lozenge(l, hue(p), p);
    c.inked(p.light, || {
        c.text_center("Tab", l.x, l.y + 12., l.w, 13., 1, WHITE)
    })
}
/// The ink reads at 4.5:1 on the bare sheet, on a chosen row and on a
/// lozenge, on every material in every style, over the desktop that is
/// hardest on it. Measured on the pixels, light and shade of the sheet
/// included.
#[test]
fn ink_reads_on_every_sheet() {
    let (r, _) = headless(16, 16).unwrap();
    let mut thin = Vec::new();
    for style in STYLES {
        for &material in Material::ALL {
            let p = skin(style, material);
            let desk = if p.light { 0 } else { 0xffffff };
            let image = r
                .snapshot(212., 118., 1., |c| {
                    under_glass(c, (12., 10., 188., 92.), desk, p);
                    let _print = c.pattern_scope(p.pattern);
                    c.inked(p.light, || c.selection(18., 42., 176., 24., 10., HUE, p));
                    let l = Lozenge {
                        x: 18.,
                        y: 72.,
                        w: 84.,
                        h: 24.,
                        r: 10.,
                        ..Default::default()
                    };
                    c.lozenge(l, hue(p), p)
                })
                .unwrap();
            // The middle colour of the box the words would stand in.
            let ground = |x: usize, y: usize, w: usize, h: usize| {
                let mut sum = [0u32; 3];
                for i in 0..w * h {
                    let at = ((y + i / w) * image.width as usize + x + i % w) * 4;
                    for (k, sum) in sum.iter_mut().enumerate() {
                        *sum += image.pixels[at + 2 - k] as u32
                    }
                }
                sum.iter().fold(0, |c, v| (c << 8) | (v / (w * h) as u32))
            };
            let places = [
                ("title", ground(26, 22, 60, 12)),
                ("row", ground(26, 48, 80, 12)),
                ("lozenge", ground(44, 78, 32, 12)),
            ];
            for (place, under) in places {
                let ratio = accent::contrast(p.ink(), under);
                if ratio < 4.5 {
                    thin.push(format!(
                        "{style:?} {material:?} {place} {under:06x} {ratio:.2}"
                    ))
                }
            }
        }
    }
    assert!(thin.is_empty(), "{thin:#?}")
}
#[test]
fn skins_know_their_style() {
    for style in STYLES {
        assert_eq!(skin(style, Material::PitchObsidian).style, style)
    }
}
