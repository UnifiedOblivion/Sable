//! Offline stills of the materials, the Dock and the window previews over a
//! drawn desktop. The compositor's part is stood in for on the CPU: the same
//! blur, saturation, tone and rim bands a live plate has. Run with
//! `SABLE_REVIEW=dir cargo test -p sable -- --ignored dock_review`.
use super::*;
use window_preview::{Card, Pose, Spot};

const SCALE: f32 = 2.;
const MATERIALS: [(&str, Material); 6] = [
    ("Pitch", Material::PitchObsidian),
    ("Pure", Material::PureObsidian),
    ("Graphite", Material::Graphite),
    ("Liquid Glass", Material::LiquidGlass),
    ("Dark Liquid Glass", Material::DarkLiquidGlass),
    ("Light Liquid Glass", Material::LightLiquidGlass),
];

/// What a still stands on.
#[derive(Clone, Copy)]
enum Desk {
    /// Saturated bands with hard edges, where refraction shows.
    Vivid,
    /// A flat middle grey, where a banded shadow shows.
    Grey,
    Dark,
    Pale,
}
fn desk(c: &Canvas, w: f32, h: f32, kind: Desk) {
    match kind {
        Desk::Grey => return c.fill(0., 0., w, h, 0., 0x808080, 1.),
        Desk::Dark => {
            c.linear(
                0.,
                0.,
                w,
                h,
                0.,
                false,
                &[(0., 0x11131c, 1.), (1., 0x07070a, 1.)],
            );
            return c.glow(w * 0.3, h * 0.9, w * 0.4, h * 0.7, 0x27406e, 0.6);
        }
        Desk::Pale => {
            return c.linear(
                0.,
                0.,
                w,
                h,
                0.,
                true,
                &[(0., 0xf4f1ea, 1.), (1., 0xdfe7f2, 1.)],
            )
        }
        Desk::Vivid => {}
    }
    c.linear(
        0.,
        0.,
        w,
        h,
        0.,
        true,
        &[
            (0., 0x0b3a8f, 1.),
            (0.35, 0x2f8fd6, 1.),
            (0.6, 0xe9ddc8, 1.),
            (0.8, 0xd8683a, 1.),
            (1., 0x3a1d52, 1.),
        ],
    );
    for i in 0..9 {
        let x = w * (i as f32 * 0.13 - 0.08);
        c.rotated(24., x, h * 0.5, || {
            c.fill(
                x,
                -h,
                w * 0.035,
                h * 3.,
                0.,
                [0x06183f, 0xf6f2e6, 0x1f6fd0][i % 3],
                0.55,
            )
        });
    }
}
fn blur(p: &mut [[f32; 3]], w: usize, h: usize, r: usize) {
    // Three box passes stand in for a Gaussian.
    let mut line = vec![[0f32; 3]; w.max(h)];
    let mut pass = |p: &mut [[f32; 3]], n: usize, step: usize, start: usize| {
        let at = |i: isize| start + i.clamp(0, n as isize - 1) as usize * step;
        let mut sum = [0f32; 3];
        for i in -(r as isize)..=r as isize {
            for k in 0..3 {
                sum[k] += p[at(i)][k]
            }
        }
        for (i, out) in line.iter_mut().take(n).enumerate() {
            *out = sum.map(|v| v / (2 * r + 1) as f32);
            for k in 0..3 {
                sum[k] += p[at(i as isize + r as isize + 1)][k] - p[at(i as isize - r as isize)][k]
            }
        }
        for (i, v) in line.iter().take(n).enumerate() {
            p[start + i * step] = *v
        }
    };
    for _ in 0..3 {
        for y in 0..h {
            pass(p, w, 1, y * w)
        }
        for x in 0..w {
            pass(p, h, w, x)
        }
    }
}
/// The desktop as a plate leaves it: blurred, saturated, toned.
fn seen(image: &Image, b: glass::Backdrop) -> Image {
    // A blurred picture has no detail to lose, so a quarter of the size will do.
    const K: usize = 4;
    let from = image.width as usize;
    let (w, h) = (from / K, image.height as usize / K);
    let mut p: Vec<[f32; 3]> = (0..w * h)
        .map(|i| {
            let at = ((i / w) * K * from + (i % w) * K) * 4;
            [2, 1, 0].map(|k| image.pixels[at + k] as f32 / 255.)
        })
        .collect();
    // The compositor's own blur is broad. The frost adds to it.
    blur(&mut p, w, h, ((7. + b.blur * 0.5) * SCALE) as usize / K + 1);
    let pixels = p
        .iter()
        .flat_map(|&[r, g, bl]| {
            let grey = 0.2126 * r + 0.7152 * g + 0.0722 * bl;
            let v = [r, g, bl].map(|c| (grey + (c - grey) * b.saturation).clamp(0., 1.));
            // As `accent::dimmed` has it, in floats: a slope of a few levels
            // would show steps.
            let light: f32 = v
                .iter()
                .zip([0.2126, 0.7152, 0.0722])
                .map(|(c, share)| c.powf(2.2) * share)
                .sum();
            let keep = (b.dim[0] * light.max(1e-6).powf(-b.dim[1])).min(1.);
            let v = v.map(|c| {
                let c = b.tone[0] * (c * keep).powf(b.tone[1]) + b.tone[2];
                (c.clamp(0., 1.) * 255.).round() as u8
            });
            [v[2], v[1], v[0], 255]
        })
        .collect();
    Image {
        pixels,
        width: w as u32,
        height: h as u32,
    }
}
struct Stage {
    r: Renderer,
    w: f32,
    h: f32,
    desk: Image,
}
impl Stage {
    fn new(w: f32, h: f32, kind: Desk) -> Self {
        let (r, _) = headless(8, 8).unwrap();
        let desk = r.snapshot(w, h, SCALE, |c| desk(c, w, h, kind)).unwrap();
        Self { r, w, h, desk }
    }
    fn plate(&self, c: &Canvas, at: (f32, f32), o: &Outline, look: Look, p: Palette) {
        if !p.glass {
            return;
        }
        let face = glass::Backdrop {
            saturation: look.saturation(),
            blur: look.extra_blur(),
            dim: p.dim,
            tone: p.tone,
            lens: p.lens(),
        };
        c.local(at.0, at.1, 1., || {
            let paint = |shape: Option<render::Shape>, b: glass::Backdrop| {
                if let Some(s) = shape {
                    let b = b.rich();
                    let saturation = b.saturation.min(2.);
                    let seen = seen(&self.desk, glass::Backdrop { saturation, ..b });
                    c.image_in(&s, &seen, -at.0, -at.1, self.w, self.h)
                }
            };
            paint(c.shape_of(o, true), face);
            if let Some(wall) = face.wall() {
                for (reach, share) in glass::WALL {
                    c.fade(share, || paint(c.wall_of(o, face.lens, reach), wall))
                }
            }
        })
    }
    /// A surface has a window of its own: it clears what is under a glass
    /// sheet there, never the plate or the desktop.
    fn window(&self, c: &Canvas, draw: impl FnOnce(&Canvas)) {
        let image = self.r.snapshot(self.w, self.h, SCALE, draw).unwrap();
        c.image(&image, 0., 0., self.w, self.h)
    }
    fn save(&self, name: &str, draw: impl FnOnce(&Canvas)) {
        let dir = std::path::PathBuf::from(
            std::env::var("SABLE_REVIEW").unwrap_or_else(|_| "target/dock-review".into()),
        );
        fs::create_dir_all(&dir).unwrap();
        let image = self
            .r
            .snapshot(self.w, self.h, SCALE, |c| {
                c.image(&self.desk, 0., 0., self.w, self.h);
                draw(c)
            })
            .unwrap();
        fs::write(dir.join(name), encode_png(&image).unwrap()).unwrap()
    }
}
fn prefs(style: InterfaceStyle) -> Preferences {
    Preferences {
        interface_style: style,
        ..Default::default()
    }
}
fn look(material: Material) -> Look {
    Look {
        material,
        ..Default::default()
    }
}
fn palette(look: Look, prefs: &Preferences) -> Palette {
    Palette::for_preferences(look, true, prefs, prefs.accent.ramp().live)
}
fn sample(r: &Renderer, prefs: &Preferences) -> Dock {
    r.set_tools(prefs);
    let mut d = Dock::default();
    d.restyle(prefs);
    d.accent = prefs.accent.ramp().live;
    d.prefs.show_clock = true;
    d.prefs.show_weather = true;
    d.weather = Some((WeatherSky::PartlyCloudy, "72°F".into()));
    d.short_date = "Thu 17".into();
    let mut tiles: Vec<_> = [
        ("Discord", Brand::Discord),
        ("Linear", Brand::Linear),
        ("Claude", Brand::Claude),
        ("Cursor", Brand::Cursor),
        ("Slack", Brand::Slack),
        ("Notion", Brand::Notion),
        ("GitHub", Brand::GitHub),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (name, brand))| dock::Tile {
        id: name.into(),
        name: name.into(),
        icon: Some(Arc::new(
            r.snapshot(64., 64., 2., |c| {
                let ink = [
                    0x5865f2, 0x24252b, 0xe8d9c9, 0x1b1b1f, 0xf6f4f7, 0xfafafa, 0x24292f,
                ][i];
                c.fill(2., 2., 60., 60., 15., ink, 1.);
                c.brand(brand, 12., 12., 40.)
            })
            .unwrap(),
        )),
        windows: [1, 0, 2, 1, 0, 0, 1][i],
        kind: ItemKind::App,
        ..Default::default()
    })
    .collect();
    tiles.insert(
        5,
        dock::Tile {
            id: "spacer".into(),
            kind: ItemKind::Spacer,
            style: SpacerStyle::Divider,
            ..Default::default()
        },
    );
    d.set_apps(tiles);
    d.update(1., true);
    d
}
const ROW: f32 = 150.;
/// One Dock standing at the foot of a row.
fn stand(stage: &Stage, c: &Canvas, d: &Dock, foot: f32, look: Look, p: Palette) {
    let at = ((stage.w - dock::WIDTH) / 2., foot - dock::FLOOR);
    stage.plate(c, at, &d.outline(), look, p);
    if let Some((tip, alpha)) = d.tip_outline() {
        let mut p = p;
        p.glass_lens = 0.;
        c.fade(alpha, || stage.plate(c, at, &tip, look, p))
    }
    stage.window(c, |c| c.local(at.0, at.1, 1., || d.draw(c, p, "9:41 AM")))
}
/// Nine apps in a row, each in another state and each with an icon that
/// leaves other room round its ink: a full plate, padded ones, a circle, a
/// bare mark and a wide one.
#[test]
#[ignore = "Writes review stills"]
fn state_review() {
    let stage = Stage::new(860., ROW * 6., Desk::Dark);
    let picture = |i: usize| {
        let image = stage.r.snapshot(64., 64., 2., |c| match i % 6 {
            0 => c.fill(0., 0., 64., 64., 15., 0x3b82f6, 1.),
            1 => c.fill(7., 7., 50., 50., 12., 0xf59e0b, 1.),
            2 => c.disc(32., 32., 30., 30., 0x22c55e, 1.),
            3 => c.disc(32., 32., 23., 23., 0xef4444, 1.),
            4 => c.text_center("A", 0., 30., 64., 62., 3, 0xf4f4f6),
            _ => c.fill(4., 14., 56., 38., 6., 0xeab308, 1.),
        });
        Some(Arc::new(image.unwrap()))
    };
    let states = [
        ("Not running", 0, false, false),
        ("Running", 1, false, false),
        ("Two windows", 2, false, false),
        ("In use", 1, true, false),
        ("In use, two windows", 2, true, false),
        ("Asks for you", 1, false, true),
        ("Launching", 0, false, false),
        ("claude", 1, false, false),
        ("codex", 1, false, false),
    ];
    let rows = [
        (InterfaceStyle::Sable, Material::LiquidGlass, 0),
        (InterfaceStyle::Dither, Material::PureObsidian, 0),
        (InterfaceStyle::Dither, Material::LightLiquidGlass, 0),
        (InterfaceStyle::Focus, Material::Graphite, 0),
        (InterfaceStyle::Sable, Material::DarkLiquidGlass, 1),
        (InterfaceStyle::Sable, Material::LightLiquidGlass, 2),
    ];
    stage.save("dock-states.png", |c| {
        for (row, (style, material, indicator)) in rows.into_iter().enumerate() {
            let prefs = Preferences {
                material,
                running_indicator: RunningIndicator::ALL[indicator],
                ..prefs(style)
            };
            let mut d = sample(&stage.r, &prefs);
            d.set_apps(
                states
                    .iter()
                    .enumerate()
                    .map(|(i, &(name, windows, front, asks))| dock::Tile {
                        id: name.into(),
                        name: name.into(),
                        icon: picture(i),
                        windows,
                        front,
                        asks,
                        ..Default::default()
                    })
                    .collect(),
            );
            let session = |harness, state| AgentSession {
                host: AgentHost::DesktopApp,
                harness,
                state,
                ..Default::default()
            };
            d.agents = Arc::from([
                session(AgentHarness::Claude, AgentStatus::Working),
                session(AgentHarness::Codex, AgentStatus::Waiting),
            ]);
            d.update(1., true);
            let launch = d.suite_count() + 6;
            let x = d.center(launch);
            d.start(x, 150.);
            d.finish(x, 150.);
            d.cancel();
            d.update(1., true);
            for _ in 0..60 {
                d.update(1. / 60., false);
            }
            let look = look(material);
            let foot = ROW * (row + 1) as f32 - 12.;
            stand(&stage, c, &d, foot, look, palette(look, &prefs))
        }
    })
}
/// Every instrument in every face, in the four layouts, on dark and pale
/// sheets, under the pointer, and with nothing to say.
#[test]
#[ignore = "Writes review stills"]
fn instrument_review() {
    use DockWidgetStyle::*;
    use WidgetKind::*;
    let kinds = [Weather, Timer, Media, System, Battery, Clock];
    let rows = [
        (0, Integrated, Material::DarkLiquidGlass, None, false),
        (1, Integrated, Material::DarkLiquidGlass, None, false),
        (2, Integrated, Material::DarkLiquidGlass, Some(1), false),
        (3, Separate, Material::LightLiquidGlass, None, false),
        (1, Separate, Material::LightLiquidGlass, Some(2), false),
        (2, Separate, Material::LightLiquidGlass, None, false),
        (0, Compact, Material::PitchObsidian, None, false),
        (1, Compact, Material::PitchObsidian, None, false),
        (0, Dial, Material::PitchObsidian, Some(0), false),
        (2, Dial, Material::PitchObsidian, None, false),
        (0, Integrated, Material::DarkLiquidGlass, None, true),
    ];
    for (name, style) in styles() {
        let height = 104.;
        let stage = Stage::new(940., height * rows.len() as f32 + 10., Desk::Dark);
        stage.save(&format!("instruments-{name}.png"), |c| {
            for (row, (face, layout, material, over, silent)) in rows.into_iter().enumerate() {
                let mut prefs = Preferences {
                    material,
                    dock_widget_style: layout,
                    dock_details: layout != Compact,
                    dock_widgets: kinds.to_vec(),
                    show_clock: true,
                    show_weather: true,
                    dock_suite: DockSuiteIcons::all(false),
                    ..prefs(style)
                };
                for kind in kinds {
                    let face = face.min(kind.faces().len() - 1);
                    prefs.widget_faces.insert(kind, face as u8);
                }
                let mut d = sample(&stage.r, &prefs);
                let few = d.apps[..2].to_vec();
                d.set_apps(few);
                let set = widgets::tests::Set::new(style);
                let blank = widgets::Blank::default();
                let s = if silent {
                    blank.sources(&prefs, widgets::when::now())
                } else {
                    widgets::Sources {
                        prefs: &prefs,
                        ..set.sources()
                    }
                };
                instruments::dress(&mut d, &s);
                d.update(1., true);
                if let Some(over) = over {
                    d.hover = Some(d.utility_anchor(kinds[over]));
                    d.update(1., true);
                }
                let look = look(material);
                let foot = height * (row + 1) as f32 - 4.;
                stand(&stage, c, &d, foot, look, palette(look, &prefs))
            }
        })
    }
}
/// The three styles, or the one that `SABLE_STYLE` names.
fn styles() -> impl Iterator<Item = (&'static str, InterfaceStyle)> {
    let only = std::env::var("SABLE_STYLE").unwrap_or_default();
    [
        ("sable", InterfaceStyle::Sable),
        ("dither", InterfaceStyle::Dither),
        ("focus", InterfaceStyle::Focus),
    ]
    .into_iter()
    .filter(move |(name, _)| only.is_empty() || only == *name)
}
#[test]
#[ignore = "Writes review stills"]
fn dock_review() {
    for (name, style) in styles() {
        for (tag, hovering) in [("rest", false), ("hover", true)] {
            let stage = Stage::new(860., ROW * 4., Desk::Vivid);
            stage.save(&format!("dock-{name}-{tag}.png"), |c| {
                for (i, (_, material)) in [1, 3, 4, 5].map(|i| MATERIALS[i]).into_iter().enumerate()
                {
                    let prefs = Preferences {
                        material,
                        ..prefs(style)
                    };
                    let look = look(material);
                    let mut d = sample(&stage.r, &prefs);
                    if hovering {
                        d.hover = Some(d.center(2));
                        d.update(1., true);
                    }
                    stand(
                        &stage,
                        c,
                        &d,
                        ROW * (i + 1) as f32 - 12.,
                        look,
                        palette(look, &prefs),
                    )
                }
            })
        }
    }
}
/// Every shape, widget style and print pattern in Dither, with a pointer on
/// an instrument or on the first icon.
#[test]
#[ignore = "Writes review stills"]
fn shape_review() {
    use DockWidgetStyle::*;
    let stage = Stage::new(860., ROW * 5., Desk::Dark);
    let rows = [
        (DockShape::Rectangular, Separate, DitherPattern::Bayer, 0),
        (DockShape::Pill, Compact, DitherPattern::Lines, 1),
        (DockShape::Nook, Dial, DitherPattern::Weave, 2),
        (DockShape::Rectangular, Dial, DitherPattern::Dots, 0),
        (DockShape::Pill, Separate, DitherPattern::Dots, 1),
    ];
    stage.save("dock-shapes.png", |c| {
        for (row, (shape, widgets, pattern, over)) in rows.into_iter().enumerate() {
            let material = [Material::PitchObsidian, Material::LightLiquidGlass][row / 3 % 2];
            let prefs = Preferences {
                material,
                dock_shape: shape,
                dock_widget_style: widgets,
                print_pattern: pattern,
                dock_icon_size: DockIconSize::ALL[row % 3],
                ..prefs(InterfaceStyle::Dither)
            };
            let look = look(material);
            let mut d = sample(&stage.r, &prefs);
            d.hover = Some(match over {
                0 => d.utility_anchor(WidgetKind::Clock),
                1 => d.center(0),
                _ => d.utility_anchor(WidgetKind::Weather),
            });
            d.update(1., true);
            let p = palette(look, &prefs);
            stand(&stage, c, &d, ROW * (row + 1) as f32 - 12., look, p)
        }
    })
}
/// Things held over the Dock: a pin on its way along the row, a pin coming
/// off, an open app coming on, a file, and one that is refused. Then a label
/// half way from one name to the next.
#[test]
#[ignore = "Writes review stills"]
fn drag_review() {
    let stage = Stage::new(860., ROW * 6.6, Desk::Vivid);
    let looks = [
        (InterfaceStyle::Sable, Material::LiquidGlass),
        (InterfaceStyle::Dither, Material::PureObsidian),
        (InterfaceStyle::Sable, Material::LightLiquidGlass),
        (InterfaceStyle::Focus, Material::Graphite),
        (InterfaceStyle::Dither, Material::DarkLiquidGlass),
        (InterfaceStyle::Sable, Material::LiquidGlass),
    ];
    stage.save("dock-drags.png", |c| {
        for (row, (style, material)) in looks.into_iter().enumerate() {
            let prefs = Preferences {
                material,
                ..prefs(style)
            };
            let mut d = sample(&stage.r, &prefs);
            let on = dock::FLOOR - 40.;
            let hold = |d: &mut Dock, i: usize, x: f32, y: f32| {
                d.start(d.center(i), on);
                d.pointer(x, y)
            };
            match row {
                0 => {
                    let x = d.center(4) + 8.;
                    hold(&mut d, 1, x, on)
                }
                1 => {
                    let x = d.center(2) + 20.;
                    hold(&mut d, 1, x, 60.)
                }
                2 => {
                    for tile in &mut d.apps[5..] {
                        tile.open_only = true
                    }
                    let x = d.center(2) + 8.;
                    hold(&mut d, 7, x, on)
                }
                3 => d.drop_x = Some(d.center(3) + 9.),
                4 => d.refused = Some((d.center(3), dock::FILES_ONLY)),
                _ => {
                    d.hover = Some(d.center(1));
                    d.update(1., true);
                    d.hover = Some(d.center(2))
                }
            }
            for _ in 0..if row == 5 { 5 } else { 90 } {
                d.update(1. / 60., false);
            }
            let look = look(material);
            let foot = ROW * 1.1 * (row + 1) as f32 - 12.;
            stand(&stage, c, &d, foot, look, palette(look, &prefs))
        }
    })
}
/// Ten moments of one icon: held down, let go, up, down and still again.
#[test]
#[ignore = "Writes review stills"]
fn hop_review() {
    const CELL: f32 = 96.;
    let stage = Stage::new(CELL * 10., 170. * 3., Desk::Vivid);
    let looks = [
        (InterfaceStyle::Sable, Material::LiquidGlass),
        (InterfaceStyle::Dither, Material::PureObsidian),
        (InterfaceStyle::Sable, Material::LightLiquidGlass),
    ];
    stage.save("motion-hop.png", |c| {
        for (row, (style, material)) in looks.into_iter().enumerate() {
            let prefs = Preferences {
                material,
                ..prefs(style)
            };
            let (look, foot) = (look(material), 170. * (row + 1) as f32 - 10.);
            let p = palette(look, &prefs);
            let mut d = sample(&stage.r, &prefs);
            d.apps[1].windows = 0;
            let x = d.center(1);
            d.start(x, 150.);
            for frame in 0..10 {
                d.update(1. / 60., false);
                if frame == 1 {
                    d.finish(x, 150.);
                }
                for _ in 0..4 {
                    d.update(1. / 120., false);
                }
                let left = CELL * frame as f32;
                c.clip(left, foot - 160., CELL - 4., 170., || {
                    let at = (left + CELL / 2. - x, foot - dock::FLOOR);
                    stage.plate(c, at, &d.outline(), look, p);
                    stage.window(c, |c| c.local(at.0, at.1, 1., || d.draw(c, p, "9:41 AM")))
                })
            }
        }
    })
}
/// The light on a glass rim, as the pointer crosses the panel and leaves.
#[test]
#[ignore = "Writes review stills"]
fn light_review() {
    let stage = Stage::new(860., 130. * 5., Desk::Vivid);
    stage.save("motion-light.png", |c| {
        let look = look(Material::LiquidGlass);
        let prefs = Preferences {
            material: look.material,
            ..prefs(InterfaceStyle::Sable)
        };
        let p = palette(look, &prefs);
        let mut d = sample(&stage.r, &prefs);
        for (row, share) in [None, Some(0.1), Some(0.5), Some(0.9), None]
            .into_iter()
            .enumerate()
        {
            d.hover = share.map(|s| dock::WIDTH * 0.5 + (s - 0.5) * 480.);
            for _ in 0..if row == 4 { 12 } else { 90 } {
                d.update(1. / 120., false);
            }
            stand(&stage, c, &d, 130. * (row + 1) as f32 - 10., look, p)
        }
    })
}
#[test]
#[ignore = "Writes review stills"]
fn material_review() {
    for (desk, tag) in [
        (Desk::Vivid, "vivid"),
        (Desk::Grey, "grey"),
        (Desk::Dark, "dark"),
        (Desk::Pale, "pale"),
    ] {
        let stage = Stage::new(960., 460., desk);
        stage.save(&format!("material-{tag}.png"), |c| {
            for (i, (name, material)) in MATERIALS.into_iter().enumerate() {
                let prefs = prefs(InterfaceStyle::Sable);
                let look = look(material);
                let p = palette(look, &prefs);
                let (x, y) = (30. + (i % 3) as f32 * 310., 30. + (i / 3) as f32 * 215.);
                let (w, h, r) = (280., 180., 18.);
                let o = Outline::Round { x, y, w, h, r };
                stage.plate(c, (0., 0.), &o, look, p);
                stage.window(c, |c| {
                    c.sheet(x, y, w, h, r, p, 18.);
                    c.inked(p.light, || {
                        c.text(name, x + 20., y + 30., 220., 14., 1, WHITE);
                        c.text(
                            "Text on the sheet",
                            x + 20.,
                            y + 52.,
                            220.,
                            12.,
                            0,
                            p.secondary_ink(),
                        );
                        c.selection(x + 10., y + 72., w - 20., 34., 9., VIOLET, p);
                        c.text("Selected row", x + 20., y + 89., 220., 13., 1, WHITE)
                    })
                })
            }
        })
    }
}
/// The desktops kept as raw pixels in the folder `SABLE_DESKS`: a width, a
/// height and the pixels of each. `SABLE_DESK` picks those with one of its
/// letters at the start of their name.
fn desks() -> Vec<(String, Image)> {
    let Ok(dir) = std::env::var("SABLE_DESKS") else {
        return vec![];
    };
    let only = std::env::var("SABLE_DESK").unwrap_or_default();
    let mut found: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "bgra"))
        .filter(|p| {
            let name = p.file_name().unwrap_or_default().to_string_lossy();
            only.is_empty() || name.starts_with(|c| only.contains(c))
        })
        .collect();
    found.sort();
    found
        .into_iter()
        .map(|p| {
            let data = fs::read(&p).unwrap();
            let size = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
            let image = Image {
                width: size(0),
                height: size(4),
                pixels: data[8..].to_vec(),
            };
            (p.file_stem().unwrap().to_string_lossy().into_owned(), image)
        })
        .collect()
}
/// The three glasses, as a panel and as a Dock, over each desktop.
#[test]
#[ignore = "Writes review stills"]
fn glass_review() {
    const GLASS: [usize; 3] = [3, 4, 5];
    for (tag, picture) in desks() {
        let mut stage = Stage::new(960., 600., Desk::Grey);
        stage.desk = stage
            .r
            .snapshot(960., 600., SCALE, |c| c.image(&picture, 0., 0., 960., 600.))
            .unwrap();
        stage.save(&format!("glass-{tag}.png"), |c| {
            for (i, (name, material)) in GLASS.map(|i| MATERIALS[i]).into_iter().enumerate() {
                let prefs = Preferences {
                    material,
                    ..prefs(InterfaceStyle::Sable)
                };
                let look = look(material);
                let p = palette(look, &prefs);
                let (x, y) = (30. + i as f32 * 310., 24.);
                panel(&stage, c, (x, y, 280., 164.), name, look, p);
                let mut d = sample(&stage.r, &prefs);
                d.hover = Some(d.center(2));
                d.update(1., true);
                stand(&stage, c, &d, 330. + i as f32 * 128., look, p)
            }
        })
    }
}
/// A sheet with a heading, a line and a chosen row on it.
fn panel(
    stage: &Stage,
    c: &Canvas,
    (x, y, w, h): (f32, f32, f32, f32),
    name: &str,
    look: Look,
    p: Palette,
) {
    let r = 18.;
    stage.plate(c, (0., 0.), &Outline::Round { x, y, w, h, r }, look, p);
    stage.window(c, |c| {
        c.sheet(x, y, w, h, r, p, 18.);
        c.inked(p.light, || {
            c.text(name, x + 20., y + 30., 220., 14., 1, WHITE);
            let quiet = p.secondary_ink();
            c.text("Text on the sheet", x + 20., y + 52., 220., 12., 0, quiet);
            c.selection(x + 10., y + 72., w - 20., 34., 9., VIOLET, p);
            c.text("Selected row", x + 20., y + 89., 220., 13., 1, WHITE)
        })
    })
}
#[test]
#[ignore = "Writes review stills"]
fn preview_review() {
    let stage = Stage::new(900., 640., Desk::Vivid);
    let shot = stage
        .r
        .snapshot(320., 200., 1., |c| {
            c.fill(0., 0., 320., 200., 0., 0x1c1f29, 1.);
            c.fill(0., 0., 70., 200., 0., 0x14161d, 1.);
            for i in 0..9 {
                c.fill(
                    86.,
                    18. + i as f32 * 19.,
                    200. - (i * 37 % 90) as f32,
                    7.,
                    3.,
                    0x7d8cb0,
                    0.6,
                )
            }
        })
        .unwrap();
    let card = |skin: Material, style, windows: &[(&str, (i32, i32), bool)]| {
        let prefs = prefs(style);
        let p = palette(look(skin), &prefs).lifted();
        let p = Palette {
            alpha: if p.glass { p.alpha.max(0.92) } else { p.alpha },
            ..p
        };
        let icon = sample(&stage.r, &prefs).apps[2].icon.clone();
        let tiles = windows
            .iter()
            .map(|(title, size, away)| window_preview::Tile::sample(title, *size, *away));
        let edges = (240., 184., 148.);
        let mut card = Card::new("Claude".into(), icon, tiles.collect(), edges, 860.);
        card.tiles[0].front = true;
        (card, p)
    };
    let draw = |c: &Canvas, card: &Card, p, pose| {
        card.draw_base(c, p, pose);
        let paint = |c: &Canvas, _, r: window_preview::Rect| c.image(&shot, r.x, r.y, r.w, r.h);
        card.draw_over(c, p, pose, Some(&paint))
    };
    let wide = ("Release notes for the dock", (1600, 1000), false);
    for (name, style) in styles() {
        stage.save(&format!("previews-{name}.png"), |c| {
            for (i, (_, material)) in [1, 3, 4, 5].map(|i| MATERIALS[i]).into_iter().enumerate() {
                let second = if i % 2 == 1 {
                    ("A second window", (1600, 1000), true)
                } else {
                    ("A tall window", (700, 1000), false)
                };
                let (mut card, p) = card(material, style, &[wide, second]);
                card.hover = [
                    Some(Spot::Tile(1)),
                    None,
                    Some(Spot::Close(0)),
                    Some(Spot::Tile(1)),
                ][i];
                let (x, y) = (20. + (i % 2) as f32 * 440., 30. + (i / 2) as f32 * 300.);
                draw(c, &card, p, Pose::rest(&card, x, y, 120. + 60. * i as f32))
            }
        });
    }
    // Growing out of an icon, then on the way from it to the next.
    let strip = Stage::new(1500., 470., Desk::Dark);
    strip.save("previews-motion.png", |c| {
        let (one, p) = card(Material::DarkLiquidGlass, InterfaceStyle::Sable, &[wide]);
        for (i, grown) in [0., 0.35, 0.7, 1.].into_iter().enumerate() {
            let pose = Pose {
                grown,
                ..Pose::rest(&one, 30. + 350. * i as f32, 20., 133.)
            };
            draw(c, &one, p, pose)
        }
        let (two, p) = card(
            Material::DarkLiquidGlass,
            InterfaceStyle::Sable,
            &[wide, wide],
        );
        let end = Pose::rest(&two, 0., 250., 206.);
        for (i, left) in [1., 0.6, 0.25, 0.].into_iter().enumerate() {
            let w = end.panel.w - (end.panel.w - one.layout.w) * left;
            let h = end.panel.h - (end.panel.h - one.layout.h) * left;
            let pose = Pose {
                panel: window_preview::Rect {
                    x: 20. + 350. * i as f32 + 40. * (1. - left) - 30. * (i as f32 / 3.),
                    y: 250. + end.panel.h - h,
                    w,
                    h,
                },
                icon: 133. + (206. - 133.) * (1. - left),
                grown: 1.,
                ink: ((0.7 - left) / 0.7_f32).clamp(0., 1.),
            };
            draw(c, &two, p, pose)
        }
    })
}
