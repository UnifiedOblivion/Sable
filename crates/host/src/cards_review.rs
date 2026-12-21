//! Offline pictures of the instrument cards: every card in every style, over
//! the kind of desktop each material has behind it. Ignored tests, so a
//! normal run draws nothing.
//!
//! `SABLE_CARDS_OUT=<dir> cargo test -p sable --bin sable cards_review -- --ignored`
use super::*;
use menu::Card;
use windows::Win32::Foundation::SYSTEMTIME;

const PAGE: (f32, f32) = (344., 400.);

pub fn looks() -> Vec<(&'static str, InterfaceStyle, Material)> {
    use InterfaceStyle::*;
    vec![
        ("sable-obsidian", Sable, Material::PureObsidian),
        ("sable-glass", Sable, Material::LiquidGlass),
        ("sable-light", Sable, Material::LightLiquidGlass),
        ("dither-obsidian", Dither, Material::PureObsidian),
        ("dither-glass", Dither, Material::LiquidGlass),
        ("dither-light", Dither, Material::LightLiquidGlass),
        ("focus-obsidian", Focus, Material::PureObsidian),
        ("focus-light", Focus, Material::LightLiquidGlass),
    ]
}
pub fn prefs(style: InterfaceStyle) -> Preferences {
    Preferences {
        interface_style: style,
        focus_desktop: true,
        ..Default::default()
    }
}
/// Dress the cards for one look, and say what their accent is there.
pub fn dress(p: &Preferences, material: Material) -> (Palette, u32) {
    let skin = Palette::for_preferences(
        Look {
            material,
            ..Default::default()
        },
        true,
        p,
        p.accent.ramp().live,
    )
    .lifted();
    menu::SKIN.set(skin);
    let hue = if skin.light {
        p.accent_on(SurfaceId::Popups)
    } else {
        p.accent.ramp().live
    };
    (skin, hue)
}
/// The blurred desktop a glass stands on, or plain dark behind a solid.
pub fn ground(c: &Canvas, skin: Palette, (w, h): (f32, f32)) {
    let (a, b) = match (skin.glass, skin.light) {
        (true, true) => (0xd3dcec, 0xa9b6cf),
        (true, false) => (0x4a5570, 0x232838),
        _ => (0x24262c, 0x17181c),
    };
    c.linear(0., 0., w, h, 0., false, &[(0., a, 1.), (1., b, 1.)]);
}
fn system() -> items::System {
    let drive = |root: &str, free: u64, total: u64| files::Space {
        root: root.into(),
        free: free << 30,
        total: total << 30,
    };
    items::System {
        drives: vec![
            drive(r"C:\", 132, 931),
            drive(r"E:\", 1204, 1863),
            drive(r"F:\", 18, 476),
        ],
        network: settings::Network {
            has_wifi: true,
            ethernet: Some(settings::EthernetInfo {
                name: "Ethernet 2".into(),
                connected: true,
                speed: "2.5 Gbps".into(),
            }),
        },
    }
}
pub fn cards(p: &Preferences) -> Vec<Card> {
    let today = SYSTEMTIME {
        wYear: 2026,
        wMonth: 12,
        wDay: 21,
        wDayOfWeek: 1,
        ..Default::default()
    };
    vec![
        weather::card(
            Some(&weather::WeatherReading::sample()),
            p,
            "Mon, Dec 21".into(),
            0,
        ),
        Card::calendar(today, "8:39 PM", p.measurement_system, 0).in_points(p.matrix_numerals()),
        Card::new("Storage & Network", system().lines(true), (0, 0)),
    ]
}
pub fn save(name: &str, image: &Image) {
    if let Some(dir) = std::env::var_os("SABLE_CARDS_OUT") {
        std::fs::write(
            std::path::Path::new(&dir).join(name),
            encode_png(image).unwrap(),
        )
        .unwrap()
    }
}
#[test]
#[ignore]
fn cards_in_every_style() {
    let (r, _) = headless(16, 16).unwrap();
    let old = menu::SKIN.get();
    let looks = looks();
    for (half, looks) in looks.chunks(4).enumerate() {
        let image = r
            .snapshot(PAGE.0 * looks.len() as f32, PAGE.1 * 3., 1.5, |c| {
                for (i, (_, style, material)) in looks.iter().enumerate() {
                    let p = prefs(*style);
                    let (skin, hue) = dress(&p, *material);
                    for (j, mut card) in cards(&p).into_iter().enumerate() {
                        card.x = menu::PAD;
                        card.y = menu::PAD;
                        card.reveal = Spring::new(1.);
                        c.local(PAGE.0 * i as f32, PAGE.1 * j as f32, 1., || {
                            ground(c, skin, PAGE);
                            card.draw(c, hue)
                        })
                    }
                }
            })
            .unwrap();
        save(&format!("cards-{half}.png"), &image);
    }
    menu::SKIN.set(old)
}
/// Ten moments of a pointer coming onto the rain hour, then the row under it
/// in the month, one twentieth of a second apart.
#[test]
#[ignore]
fn cards_in_motion() {
    let (r, _) = headless(16, 16).unwrap();
    let old = menu::SKIN.get();
    let p = prefs(InterfaceStyle::Dither);
    let (skin, hue) = dress(&p, Material::PureObsidian);
    let mut cards = cards(&p);
    cards.truncate(2);
    for (card, at) in cards.iter_mut().zip([(130., 280.), (150., 180.)]) {
        (card.x, card.y) = (menu::PAD, menu::PAD);
        card.reveal = Spring::new(1.);
        card.point(Some((card.x + at.0, card.y + at.1)));
    }
    let image = r
        .snapshot(PAGE.0 * 5., PAGE.1 * 2. + 300., 1.2, |c| {
            for step in 0..10 {
                let (col, row) = ((step % 5) as f32, (step / 5) as f32);
                c.local(PAGE.0 * col, PAGE.1 * row, 1., || {
                    ground(c, skin, PAGE);
                    cards[0].draw(c, hue)
                });
                if step < 5 {
                    c.local(PAGE.0 * col, PAGE.1 * 2., 1., || {
                        ground(c, skin, (PAGE.0, 300.));
                        cards[1].draw(c, hue)
                    })
                }
                for card in &mut cards {
                    card.update(true, 0.05, false);
                    if let Some(face) = &mut card.weather {
                        face.advance(0.05)
                    }
                }
            }
        })
        .unwrap();
    save("motion.png", &image);
    menu::SKIN.set(old)
}
/// What a step of the scene costs, against the whole card. Run in release:
/// `cargo test --release -p sable --bin sable card_cost -- --ignored --nocapture`
#[test]
#[ignore]
fn card_cost() {
    let (r, mut bounds) = headless(516, 600).unwrap();
    let old = menu::SKIN.get();
    let p = prefs(InterfaceStyle::Dither);
    let (_, hue) = dress(&p, Material::LiquidGlass);
    (bounds.right, bounds.bottom) = (516, 600);
    let median = |mut times: Vec<f64>| {
        times.sort_by(f64::total_cmp);
        (times[times.len() / 2], times[times.len() * 19 / 20])
    };
    for sky in WeatherSky::ALL {
        let mut reading = weather::WeatherReading::sample();
        reading.sky = *sky;
        let mut card = weather::card(Some(&reading), &p, "Mon, Dec 21".into(), 0);
        (card.x, card.y) = (menu::PAD, menu::PAD);
        card.reveal = Spring::new(1.);
        let mut cache = None;
        let (mut whole, mut step) = (Vec::new(), Vec::new());
        for _ in 0..60 {
            let t = std::time::Instant::now();
            r.frame_with_overlay(
                &mut cache,
                bounds,
                1.5,
                card.scene_box().unwrap(),
                |c| card.draw_base(c, hue),
                |c| card.draw_scene(c),
            )
            .unwrap();
            whole.push(t.elapsed().as_secs_f64() * 1000.)
        }
        for _ in 0..200 {
            card.weather.as_mut().unwrap().advance(1. / 30.);
            let t = std::time::Instant::now();
            assert!(r
                .patch_overlay(&mut cache, bounds, 1.5, |c| card.draw_scene(c))
                .unwrap()
                .is_some());
            step.push(t.elapsed().as_secs_f64() * 1000.)
        }
        let (whole, step) = (median(whole), median(step));
        println!(
            "{sky:?}: step p50 {:.3} p95 {:.3} ms, whole card p50 {:.3} p95 {:.3} ms",
            step.0, step.1, whole.0, whole.1
        )
    }
    menu::SKIN.set(old)
}
/// Every status light: its still, then ten steps through its period. Below
/// them, the optical weather marks and the shared halftone fields.
#[test]
#[ignore]
fn lights_and_marks() {
    use render::Signal::*;
    let (r, _) = headless(16, 16).unwrap();
    let p = prefs(InterfaceStyle::Dither);
    let style = SignalStyle::from_prefs(&p, VIOLET);
    let image = r
        .snapshot(900., 1180., 1.5, |c| {
            c.fill(0., 0., 900., 1180., 0., 0x101114, 1.);
            for (row, kind) in [
                Listening, Searching, Thinking, Writing, Coding, Uploading, Syncing, Done,
                Attention, Speaking, Error,
            ]
            .into_iter()
            .enumerate()
            {
                let y = 12. + row as f32 * 60.;
                for col in 0..=10 {
                    let t = (col > 0).then(|| (col - 1) as f32 * 0.16);
                    c.signal(12. + col as f32 * 60., y, 48., kind, t, 0.7, style);
                    if col < 2 {
                        c.signal(690. + col as f32 * 34., y + 12., 22., kind, t, 0.7, style)
                    }
                }
                c.text(&format!("{kind:?}"), 780., y + 24., 100., 12., 1, WHITE)
            }
            for (row, pale) in [false, true].into_iter().enumerate() {
                let y = 690. + row as f32 * 130.;
                if pale {
                    c.fill(0., y - 8., 900., 130., 0., 0xd3dcec, 1.)
                }
                c.inked(pale, || {
                    for (i, sky) in WeatherSky::ALL.iter().enumerate() {
                        let x = 12. + i as f32 * 98.;
                        c.weather_mark(*sky, x, y, 84., 0., 0., 0.);
                        c.weather_mark(*sky, x + 4., y + 90., 22., 0., 0., 0.);
                    }
                })
            }
            let y = 970.;
            c.halftone(20., y, 400., 40., VIOLET, 0.8);
            c.halftone(460., y, 160., 10., VIOLET, 0.8);
            c.dither_fade(20., y + 70., 400., 20., VIOLET, 0.9);
            c.dither_fade(460., y + 70., 60., 10., WHITE, 0.6);
            c.dither_fade(560., y + 70., 200., 14., WHITE, 0.6);
        })
        .unwrap();
    save("lights.png", &image)
}
