//! Offline pictures of Search, its menus and the icon family, for a person
//! to look at. Run with `SABLE_REVIEW=<folder> cargo test -p sable --bin
//! sable -- --ignored review_`. No window, hotkey or saved state is touched.
use super::*;
use platform_win::preferences::InterfaceStyle;

pub(super) type Look = (&'static str, InterfaceStyle, Material);
pub(super) const LOOKS: [Look; 7] = [
    (
        "sable-obsidian",
        InterfaceStyle::Sable,
        Material::PureObsidian,
    ),
    ("sable-glass", InterfaceStyle::Sable, Material::LiquidGlass),
    (
        "sable-light",
        InterfaceStyle::Sable,
        Material::LightLiquidGlass,
    ),
    ("dither", InterfaceStyle::Dither, Material::PureObsidian),
    ("focus", InterfaceStyle::Focus, Material::PureObsidian),
    (
        "sable-dark",
        InterfaceStyle::Sable,
        Material::DarkLiquidGlass,
    ),
    (
        "sable-pitch",
        InterfaceStyle::Sable,
        Material::PitchObsidian,
    ),
];
pub(super) fn out() -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(
        std::env::var("SABLE_REVIEW").expect("SABLE_REVIEW names the folder"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
pub(super) fn save(name: &str, img: &Image) {
    std::fs::write(out().join(format!("{name}.png")), encode_png(img).unwrap()).unwrap()
}
pub(super) fn styled(bar: &mut Launcher, (_, style, material): Look) -> Palette {
    bar.prefs.interface_style = style;
    bar.prefs.focus_desktop = true;
    let live = bar.prefs.accent.ramp().live;
    let p = Palette::for_preferences(
        render::Look {
            material,
            ..Default::default()
        },
        true,
        &bar.prefs,
        live,
    );
    bar.hue = if p.light {
        bar.prefs.accent.on(material.accent_surface()).1
    } else {
        live
    };
    menu::SKIN.set(p.lifted());
    menu::HOW.set(Manner::new(&p, &bar.prefs, false));
    p
}
/// A dusk behind the glass: bright low on the right, deep at the top.
pub(super) fn desktop(c: &Canvas, w: f32, h: f32) {
    c.linear(
        0.,
        0.,
        w,
        h,
        0.,
        false,
        &[(0., 0x353064, 1.), (0.6, 0x8a6797, 1.), (1., 0x3c3a68, 1.)],
    );
    c.glow(w * 0.9, h * 0.62, w * 0.4, h * 0.4, 0xe0a08c, 0.8);
}
fn app_icon(hue: u32) -> Arc<Image> {
    let (r, _) = headless(96, 96).unwrap();
    let img = r
        .snapshot(96., 96., 1., |c| {
            c.linear(
                4.,
                4.,
                88.,
                88.,
                22.,
                false,
                &[
                    (0., mix(hue, WHITE, 0.3), 1.),
                    (1., mix(hue, INK, 0.25), 1.),
                ],
            );
            c.dot(48., 48., 20., WHITE, 0.95);
            c.dot(48., 48., 9., hue, 1.)
        })
        .unwrap();
    Arc::new(img)
}
pub(super) fn catalogue() -> Launcher {
    let mut bar = Launcher::new(true);
    let names = [
        ("Vivaldi", 0xef4444),
        ("Discord", 0x5865f2),
        ("Display Studio", 0x22a6b3),
        ("Figma", 0xa259ff),
        ("Linear", 0x5e6ad2),
        ("Spotify", 0x1db954),
        ("Visual Studio Code", 0x2f80ed),
    ];
    bar.install(Inventory {
        apps: names
            .iter()
            .enumerate()
            .map(|(i, (name, _))| Application {
                id: format!("app-{i}"),
                name: name.to_string(),
                target: format!("C:/Program Files/{name}/{name}.exe"),
                source: "Start menu",
                windows: if i < 2 { vec![(1, 1)] } else { vec![] },
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    });
    let mut cache = icons::Cache::new(0, 0, false, None);
    for (i, (_, hue)) in names.iter().enumerate() {
        cache.images.insert(format!("app-{i}"), app_icon(*hue));
    }
    bar.icons = Some(cache);
    for (i, state) in [
        "On",
        "On",
        "On",
        "72%",
        "Off",
        "Off",
        "Off",
        "Speakers",
        "Studio mic",
        "64%",
        "Off",
    ]
    .into_iter()
    .enumerate()
    {
        bar.states[i] = state.into()
    }
    bar
}
pub(super) fn files(bar: &mut Launcher, names: &[(&str, u64)]) {
    let now = artifacts::now_ms();
    for (i, (name, bytes)) in names.iter().enumerate() {
        bar.search.add_file_with_info(
            bar.search.generation,
            name,
            &format!("C:/Studio/Coast/{name}"),
            "Studio  ›  Coast",
            Some(search::FileInfo {
                bytes: *bytes,
                modified_ms: Some(now - 720_000 * (i + 1) as u64),
            }),
        )
    }
    bar.place_web_row()
}
const FILES: [(&str, u64); 5] = [
    ("Display calibration 2026.pdf", 2516582),
    ("Display panel notes.txt", 3276),
    ("display-mockup.png", 849920),
    (
        "Atlas display measurements and early sketches.flac",
        49299238,
    ),
    ("displays.toml", 812),
];
pub(super) fn shoot(bar: &Launcher, p: Palette, scale: f32) -> Image {
    let (r, _) = headless(1, 1).unwrap();
    r.set_tools(&bar.prefs);
    let shown = bar.light_through(false) > 0.;
    let outline = shown.then(|| bar.outline());
    over_desktop(&r, (bar.room() + 40., 524.), scale, p, &outline, |c| {
        if shown {
            bar.draw(c, p)
        }
    })
}
/// A surface as Windows shows it. A glass leaves the desktop out of its own
/// picture: Windows tones what is behind each outline and lays the surface
/// over it, and so does this.
pub(super) fn over_desktop<'a>(
    r: &Renderer,
    (w, h): (f32, f32),
    scale: f32,
    p: Palette,
    outlines: impl IntoIterator<Item = &'a Outline>,
    draw: impl FnOnce(&Canvas),
) -> Image {
    let mut desk = r.snapshot(w, h, scale, |c| desktop(c, w, h)).unwrap();
    let shade: Vec<u8> = (0..256)
        .map(|v| platform_win::accent::toned(v * 0x010101, p.tone) as u8)
        .collect();
    let wide = desk.width as usize;
    for outline in outlines.into_iter().filter(|_| p.glass) {
        let Outline::Round { x, y, w, h, r } = *outline else {
            continue;
        };
        let inside = |px: f32, py: f32| {
            let dx = (x + r - px).max(px - (x + w - r)).max(0.);
            let dy = (y + r - py).max(py - (y + h - r)).max(0.);
            dx.hypot(dy) < r && (x..x + w).contains(&px) && (y..y + h).contains(&py)
        };
        for (n, pixel) in desk.pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let at = |v: usize| (v as f32 + 0.5) / scale;
            if inside(at(n % wide), at(n / wide)) {
                for v in &mut pixel[..3] {
                    *v = shade[*v as usize]
                }
            }
        }
    }
    let surface = Arc::new(r.snapshot(w, h, scale, draw).unwrap());
    let desk = Arc::new(desk);
    r.snapshot(w, h, scale, |c| {
        c.image_arc(&desk, 0., 0., w, h);
        c.image_arc(&surface, 0., 0., w, h)
    })
    .unwrap()
}
/// A day's use, so the stage has something on it.
pub(super) fn used(bar: &mut Launcher) {
    for name in ["spotify", "linear", "visual studio code", "figma"] {
        bar.set(name);
        bar.search.remember(name, day())
    }
    bar.set("");
    bar.update(1., true);
}
#[test]
#[ignore]
fn review_search() {
    for look in LOOKS {
        let mut b = catalogue();
        b.preview = false;
        let p = styled(&mut b, look);
        used(&mut b);
        // The pointer has just crossed the stage.
        b.point(Some((250., 120.)));
        b.update(1. / 60., false);
        b.point(Some((430., 128.)));
        b.update(1. / 60., false);
        save(&format!("home-{}", look.0), &shoot(&b, p, 1.));
        b.point(None);
        b.set("display");
        files(&mut b, &FILES);
        b.update(1., true);
        b.file_elapsed = 0.31;
        save(&format!("files-{}", look.0), &shoot(&b, p, 1.));
        b.file_elapsed = 0.;
        b.select(4);
        b.hover.target = Some(Hit::Row(2));
        b.update(1., true);
        save(&format!("chosen-{}", look.0), &shoot(&b, p, 1.));
        b.hover.target = None;
        b.prefs.launcher_density = LauncherDensity::Compact;
        b.set("bluetooth");
        b.update(1., true);
        save(&format!("dense-{}", look.0), &shoot(&b, p, 1.));
        b.prefs.launcher_density = LauncherDensity::Comfortable;
        b.set("define serendipity");
        b.update(1., true);
        save(&format!("define-{}", look.0), &shoot(&b, p, 1.));
        b.set("display");
        files(&mut b, &FILES);
        b.preview = true;
        b.update(1., true);
        save(&format!("pane-{}", look.0), &shoot(&b, p, 1.));
        b.show_menu(None);
        b.update(1., true);
        save(&format!("actions-{}", look.0), &shoot(&b, p, 1.));
        b.menu = None;
        b.prefs.search_layout = platform_win::preferences::SearchLayout::Classic;
        b.update(1., true);
        save(&format!("classic-{}", look.0), &shoot(&b, p, 1.));
    }
}
#[test]
#[ignore]
fn review_answers() {
    for look in LOOKS {
        let mut b = catalogue();
        let p = styled(&mut b, look);
        for (name, query, pane) in [
            ("sum", "(1280 * 720) / 1024", false),
            ("unit", "12 km to mi", false),
            ("time", "9:30 am new york to tokyo", true),
            ("color", "#8B5CF6", true),
            ("share", "18% of 249", false),
            ("days", "days until 14 february", false),
            ("day", "in 3 weeks", false),
            ("id", "uuid", false),
        ] {
            b.preview = pane;
            b.set(query);
            b.update(1., true);
            save(&format!("answer-{name}-{}", look.0), &shoot(&b, p, 1.));
        }
    }
}
#[test]
#[ignore]
fn review_menus() {
    let prefs = Preferences {
        show_clock: true,
        show_weather: true,
        ..Default::default()
    };
    for look in LOOKS {
        let mut b = catalogue();
        let p = styled(&mut b, look);
        let app = b.inventory.apps[0].clone();
        let shot = || menu::shelf_items(artifacts::Kind::Shot);
        let menus: Vec<Menu> = [
            menu::surface_items(&prefs),
            menu::utility_items(&prefs),
            menu::app_items(&app, true, true),
            shot(),
            shot(),
        ]
        .into_iter()
        .enumerate()
        .map(|(n, rows)| {
            let last = rows.len() - 1;
            let mut m = Menu::new(rows, Some(0), if n == 2 { 3 } else { 0 });
            m.x = 24. + n.min(3) as f32 * 332.;
            m.y = if n == 4 { 330. } else { 24. };
            m.start([0, 6, 1, 1, last][n]);
            if n == 4 {
                m.arm(last, 0.);
            }
            m.update(1., true);
            m
        })
        .collect();
        let outlines: Vec<Outline> = menus.iter().map(Menu::outline).collect();
        let (r, _) = headless(1, 1).unwrap();
        r.set_tools(&b.prefs);
        let img = over_desktop(&r, (1360., 630.), 1., p, &outlines, |c| {
            for m in &menus {
                m.draw_accent(c, b.hue)
            }
        });
        save(&format!("menus-{}", look.0), &img);
    }
}
/// Menus in motion: growing out of what was pressed, turning a page, a mark
/// drawing itself, and a row that asks for a second press.
#[test]
#[ignore]
fn review_menu_motion() {
    let step = 1. / 60.;
    for look in [LOOKS[1], LOOKS[3], LOOKS[4]] {
        let mut b = catalogue();
        let p = styled(&mut b, look);
        let (r, _) = headless(1, 1).unwrap();
        r.set_tools(&b.prefs);
        let frame = |m: &Menu| {
            over_desktop(&r, (344., 390.), 1., p, &[m.outline()], |c| {
                m.draw_accent(c, b.hue)
            })
        };
        let new = |rows| {
            let mut m = Menu::new(rows, Some(0), 0);
            (m.x, m.y) = (20., 20.);
            m
        };
        let view = (0., 0., 344., 390.);
        let prefs = Preferences {
            show_clock: true,
            ..Default::default()
        };
        let mut m = new(menu::surface_items(&prefs));
        m.from = Some((172., 380.));
        let name = format!("film-menu-open-{}", look.0);
        film(&name, (6, 2), view, |i| {
            if i < 9 {
                m.update(if i == 0 { step } else { step * 1.6 }, false);
            } else {
                m.leave(step * 1.6, false);
            }
            frame(&m)
        });
        let mut m = new(menu::surface_items(&prefs));
        m.navigate(2);
        m.update(1., true);
        let name = format!("film-menu-page-{}", look.0);
        film(&name, (6, 2), view, |i| {
            match i {
                1 => m.page(menu::widget_items(|id| id == dock::MEDIA)),
                7 => m.hover = Some(2),
                _ => (),
            }
            m.update(step * 1.5, false);
            frame(&m)
        });
        // Asked once, then let go of, then a mark that changes as it goes.
        let mut m = new(menu::shelf_items(artifacts::Kind::Shot));
        m.start(6);
        m.update(1., true);
        let name = format!("film-menu-ask-{}", look.0);
        film(&name, (6, 1), (20., 190., 304., 120.), |i| {
            if i == 1 {
                m.arm(6, 0.);
            }
            m.update(step * 2.5, false);
            frame(&m)
        });
        let mut m = new(menu::utility_items(&Preferences {
            show_weather: true,
            ..prefs
        }));
        m.start(6);
        m.update(1., true);
        m.arm(6, 0.);
        let name = format!("film-menu-mark-{}", look.0);
        film(&name, (6, 1), (20., 190., 304., 200.), |i| {
            if i > 0 {
                m.leave(step * 1.8, false);
            }
            frame(&m)
        });
    }
}
/// While the caret breathes over a kept Search, each step is the picture
/// Search would have had drawn whole, wherever the caret stands.
#[test]
fn the_caret_breathes_over_a_still_search() {
    let (r, _) = headless(16, 16).unwrap();
    let skin = menu::SKIN.get();
    for (n, look) in LOOKS.into_iter().enumerate() {
        let scale = [1., 1.25, 1.5][n % 3];
        let mut b = catalogue();
        let p = styled(&mut b, look);
        b.preview = n % 2 == 1;
        let long = "a line that is longer than the field has room for, so that it is shifted";
        for (query, cursor, menu) in [
            ("", 0, false),
            ("display", 7, false),
            ("display", 2, false),
            (long, 71, false),
            (long, 40, false),
            ("display", 7, true),
        ] {
            b.set(query);
            b.move_cursor(cursor);
            if menu {
                b.show_menu(None)
            }
            b.update(1., true);
            b.reveal = Spring::new(1.);
            let bounds = windows::Win32::Foundation::RECT {
                left: 0,
                top: 0,
                right: ((b.room() + 40.) * scale) as i32,
                bottom: (524. * scale) as i32,
            };
            let (mut whole, mut kept) = (None, None);
            for step in 0..5 {
                b.blink = 0.5 + step as f32 * 0.23;
                r.frame(&mut whole, bounds, scale, |c| b.draw(c, p))
                    .unwrap();
                let still = |c: &Canvas| b.draw_still(c, p);
                let breath = |c: &Canvas| b.draw_breath(c, p);
                if step == 0 {
                    let patch = b.caret_box(&r).unwrap();
                    r.frame_with_overlay(&mut kept, bounds, scale, patch, still, breath)
                        .unwrap()
                } else {
                    let drawn = r.patch_overlay(&mut kept, bounds, scale, breath);
                    assert!(drawn.unwrap().is_some())
                }
                assert!(
                    whole.as_ref().unwrap().pixels() == kept.as_ref().unwrap().pixels(),
                    "{} {query:?} at {cursor}, step {step}",
                    look.0
                )
            }
        }
        // A menu that lies over the caret, and no caret.
        b.show_menu(Some((80., 60.)));
        b.update(1., true);
        assert!(b.caret_box(&r).is_none());
        b.set("display");
        b.select_all = true;
        assert!(b.caret_box(&r).is_none())
    }
    menu::SKIN.set(skin)
}
/// Between two steps the caret looks the same, and while its light changes
/// it has a step with every frame.
#[test]
fn the_caret_sleeps_only_while_its_light_holds() {
    let (r, _) = headless(16, 16).unwrap();
    let mut b = catalogue();
    b.set("display");
    let mut steps = 0;
    let light = |b: &mut Launcher, at: f64| {
        b.blink = at as f32;
        b.caret_alpha()
    };
    for ms in 0..1500 {
        let at = f64::from(ms) / 1000.;
        let now = light(&mut b, at);
        let wait = b.caret_wait(&r);
        assert!(wait > 0.);
        if wait <= crate::native::frame_interval(false) {
            steps += 1
        } else {
            let mut rest = 0.;
            while rest < wait - 1e-4 {
                assert_eq!(light(&mut b, at + rest), now, "{at} and {rest} on");
                rest += 1e-3
            }
        }
    }
    // It changes for half of each second, and holds for the first half.
    assert!((470..520).contains(&steps), "{steps}")
}
/// Milliseconds to draw one Search frame, less an empty one.
#[test]
#[ignore]
fn bench_frames() {
    let (r, _) = headless(1, 1).unwrap();
    let time = |f: &dyn Fn(&Canvas)| {
        let mut all: Vec<f64> = (0..240)
            .map(|_| {
                let t = std::time::Instant::now();
                std::hint::black_box(r.snapshot(1000., 524., 1., f).unwrap());
                t.elapsed().as_secs_f64() * 1000.
            })
            .collect();
        all.sort_by(f64::total_cmp);
        // The quietest frame: other work on the machine only ever adds.
        all[0]
    };
    let empty = time(&|_| {});
    let mut b = Launcher::new(true);
    let p = Palette::for_preferences(
        render::Look::default(),
        true,
        &b.prefs,
        b.prefs.accent.ramp().live,
    );
    menu::SKIN.set(p.lifted());
    for (name, query, pane, open) in [
        ("home", "", false, false),
        ("results", "display", false, false),
        ("preview", "display", true, false),
        ("actions", "display", true, true),
        ("answer", "9:30 am new york to tokyo", false, false),
    ] {
        b.menu = None;
        b.preview = pane;
        b.set(query);
        if open {
            b.show_menu(None)
        }
        b.update(1., true);
        println!("FRAME {name} {:.3}", time(&|c| b.draw(c, p)) - empty);
    }
}
/// Milliseconds from a key to the frame that shows its results: ranking,
/// placing and drawing into the buffer Windows is handed. Each letter of
/// some ordinary queries is one sample.
#[test]
#[ignore]
fn bench_key_to_result() {
    let (r, bounds) = headless(1000, 524).unwrap();
    for (name, pane) in [("list", false), ("preview", true)] {
        let mut b = catalogue();
        b.preview = pane;
        let p = styled(&mut b, LOOKS[3]);
        r.set_tools(&b.prefs);
        let mut cache = None;
        let (mut rank, mut whole) = (vec![], vec![]);
        for round in 0..9 {
            for query in ["display", "disc", "sound", "visual", "shelf"] {
                b.set("");
                b.update(1., true);
                for (n, letter) in query.chars().enumerate() {
                    let t = std::time::Instant::now();
                    b.edit(Some(letter), false);
                    if n == 0 {
                        files(&mut b, &FILES[..2])
                    }
                    let ranked = t.elapsed();
                    b.update(1. / 60., false);
                    r.frame(&mut cache, bounds, 1., |c| b.draw(c, p)).unwrap();
                    // The first round fills the caches, as the first use does.
                    if round > 0 {
                        rank.push(ranked.as_secs_f64() * 1000.);
                        whole.push(t.elapsed().as_secs_f64() * 1000.)
                    }
                }
            }
        }
        for (what, all) in [("rank", &mut rank), ("key to result", &mut whole)] {
            all.sort_by(f64::total_cmp);
            let at = |k: f64| all[((all.len() - 1) as f64 * k) as usize];
            println!(
                "KEY {name} {what}: median {:.3} p95 {:.3} ms ({} keys)",
                at(0.5),
                at(0.95),
                all.len()
            )
        }
    }
}
/// A stand-in for a capture: a page, a poster or a palette.
fn capture(n: usize) -> Arc<Image> {
    let (r, _) = headless(1, 1).unwrap();
    let img = r
        .snapshot(384., 192., 1., |c| match n % 3 {
            0 => {
                let sky = [(0., 0x21304f, 1.), (0.6, 0xd98a6a, 1.), (1., 0xf3c98f, 1.)];
                c.linear(0., 0., 384., 192., 0., false, &sky);
                c.dot(262., 112., 26., 0xfff0d2, 1.);
                c.fill(0., 138., 384., 54., 0., 0x1c2a3f, 1.);
                c.text("After the last light", 26., 40., 300., 24., 1, 0xffffff)
            }
            1 => {
                c.fill(0., 0., 384., 192., 0., 0xfafafa, 1.);
                c.fill(26., 24., 120., 12., 3., 0x222222, 1.);
                for i in 0..6 {
                    let w = [300., 260., 310., 210., 290., 150.][i];
                    c.fill(26., 58. + i as f32 * 20., w, 7., 3., 0xb9b9c2, 1.)
                }
            }
            _ => {
                for (i, hue) in [0x2b2d42, 0x6d597a, 0xb56576, 0xe56b6f, 0xeaac8b]
                    .into_iter()
                    .enumerate()
                {
                    c.fill(i as f32 * 76.8, 0., 77., 192., 0., hue, 1.)
                }
            }
        })
        .unwrap();
    Arc::new(img)
}
#[test]
#[ignore]
fn review_shelf() {
    for look in LOOKS {
        let root = std::env::temp_dir().join(format!("sable-shelf-review-{}", look.0));
        let mut b = cards::stocked(&root);
        let pictured = b.card_wants();
        for (n, id) in pictured.into_iter().enumerate() {
            b.shelf.cards.insert(id, capture(n));
        }
        b.preview = false;
        let p = styled(&mut b, look);
        b.select(1);
        b.hover.target = Some(Hit::Row(2));
        b.update(1., true);
        save(&format!("shelf-{}", look.0), &shoot(&b, p, 1.));
        // One card in the hand, over the place it left.
        b.press_at = (b.card_left(2) + 60., 150.);
        let (r, _) = headless(1, 1).unwrap();
        r.set_tools(&b.prefs);
        let (hand, _) = b.card_in_hand(&r, 2, 1., p).unwrap();
        let id = b.card_wants()[1];
        b.carry_card(Some(id));
        let under = Arc::new(shoot(&b, p, 1.));
        let img = r.snapshot(under.width as f32, under.height as f32, 1., |c| {
            c.image_arc(&under, 0., 0., under.width as f32, under.height as f32);
            c.image_arc(&hand, 400., 190., hand.width as f32, hand.height as f32)
        });
        save(&format!("shelf-hand-{}", look.0), &img.unwrap());
        b.carry_card(None);
        b.update(1., true);
        if look.0 != "sable-obsidian" {
            b.choose_category(SearchCategory::All);
            b.choose_category(SearchCategory::Shelf);
            let name = format!("film-shelf-{}", look.0);
            film(&name, (6, 2), (20., 85., 700., 375.), |i| {
                if i == 7 {
                    b.shelf_lands()
                }
                b.update(if i == 0 { 0. } else { 1. / 24. }, false);
                shoot(&b, p, 1.)
            })
        }
        drop(b);
        let _ = std::fs::remove_dir_all(root);
        let mut b = catalogue();
        b.preview = false;
        let p = styled(&mut b, look);
        b.choose_category(SearchCategory::Shelf);
        b.update(1., true);
        save(&format!("shelf-empty-{}", look.0), &shoot(&b, p, 1.));
        b.clear_session();
        b.prefs.search_compact = true;
        b.apply_preview();
        b.preview = false;
        b.update(1., true);
        save(&format!("compact-{}", look.0), &shoot(&b, p, 1.));
    }
}
/// Frames of one motion side by side: `cols` to a row, each cut to `view`.
fn film(
    name: &str,
    (cols, rows): (usize, usize),
    view: (f32, f32, f32, f32),
    mut frame: impl FnMut(usize) -> Image,
) {
    let (x, y, w, h) = view;
    let frames: Vec<Arc<Image>> = (0..cols * rows).map(|i| Arc::new(frame(i))).collect();
    let (r, _) = headless(1, 1).unwrap();
    let img = r
        .snapshot(cols as f32 * (w + 6.), rows as f32 * (h + 6.), 1., |c| {
            for (i, img) in frames.iter().enumerate() {
                let (l, t) = ((i % cols) as f32 * (w + 6.), (i / cols) as f32 * (h + 6.));
                c.clip(l, t, w, h, || {
                    c.image_arc(img, l - x, t - y, img.width as f32, img.height as f32)
                })
            }
        })
        .unwrap();
    save(name, &img)
}
#[test]
#[ignore]
fn review_motion() {
    let look = LOOKS[3];
    let step = 1. / 60.;
    // Compact opening as the first letter is typed.
    let mut b = catalogue();
    b.prefs.search_compact = true;
    b.apply_preview();
    b.preview = false;
    let p = styled(&mut b, look);
    b.update(1., true);
    film("film-compact", (5, 2), (0., 0., 740., 524.), |i| {
        if i == 1 {
            b.set("display")
        }
        b.update(if i == 0 { 0. } else { step * 1.5 }, false);
        shoot(&b, p, 1.)
    });
    // Opening from the field, and closing back into it.
    let mut b = catalogue();
    b.preview = false;
    let p = styled(&mut b, look);
    used(&mut b);
    b.reveal = Spring::new(0.);
    film("film-open", (6, 2), (0., 0., 740., 524.), |i| {
        if i < 7 {
            b.update(if i == 0 { 0. } else { step * 2. }, false);
        } else {
            b.reveal.fade(false, 0.18, 0.14, step * 1.5, false);
        }
        shoot(&b, p, 1.)
    });
    // The preview pane coming out of the panel, and going back in.
    let mut b = catalogue();
    b.preview = false;
    let p = styled(&mut b, LOOKS[1]);
    b.set("display");
    b.update(1., true);
    film("film-preview", (4, 3), (0., 0., 1000., 524.), |i| {
        if i == 1 || i == 7 {
            b.toggle_preview()
        }
        b.update(step * 1.8, false);
        shoot(&b, p, 1.)
    });
    // The plate going from one row to the next, then five quick repeats.
    let mut b = catalogue();
    b.preview = false;
    let p = styled(&mut b, look);
    b.update(1., true);
    film("film-select", (6, 2), (20., 80., 330., 380.), |i| {
        match i {
            1 => b.select(1),
            8.. => b.select(b.search.index() + 1),
            _ => (),
        }
        b.update(step, false);
        shoot(&b, p, 1.)
    });
    // Files arriving under what is already there.
    b.set("display");
    b.update(1., true);
    film("film-stream", (6, 2), (20., 40., 420., 420.), |i| {
        if i % 4 == 1 {
            files(&mut b, &FILES[i / 4..i / 4 + 1])
        }
        b.update(step, false);
        b.file_elapsed = 0.1 + i as f32 * 0.08;
        shoot(&b, p, 1.)
    });
}
#[test]
#[ignore]
fn review_icons() {
    use Glyph::*;
    let all = [
        Gear, Wifi, Bluetooth, Sun, Moon, Night, BellOff, Airplane, Volume, Headphones, Ethernet,
        Mic, Display, DisplayOff, Keyboard, Network, Shield, Battery, Sliders, Grid, Folder, File,
        Image, Code, Terminal, Search, Lasso, Sparkles, Play, Pause, Prev, Next, Copy, External,
        FolderOpen, Pin, Check, Close, Right, More, Command, Clock, Return, Hub, Camera, Wave,
        Left, Plus, Trash, Mute, VolumeLow, Drive, Spacer, Divider, Stop, Pencil, Video, Film,
        Power, Lock, Restart, SignOut, Agents, Tray, Memo, Reply, Memory, Alarm, Timer, TextScan,
        Warning, Window, Shelf, Identifier, Cloud, CloudOff, Degrees,
    ];
    let cols = 13;
    let rows = all.len().div_ceil(cols);
    let (cw, ch) = (152., 84.);
    let (w, h) = (cols as f32 * cw, rows as f32 * ch);
    let (r, _) = headless(1, 1).unwrap();
    let img = r
        .snapshot(w, h * 2., 1., |c| {
            for (half, (paper, ink)) in [(0x0c0c0e, WHITE), (0xededf1, 0x16161a)]
                .into_iter()
                .enumerate()
            {
                let top = half as f32 * h;
                c.fill(0., top, w, h, 0., paper, 1.);
                for (i, g) in all.into_iter().enumerate() {
                    let x = (i % cols) as f32 * cw + 8.;
                    let y = top + (i / cols) as f32 * ch + 10.;
                    c.glyph(g, x, y + 24., 16., ink);
                    c.glyph(g, x + 22., y + 22., 20., ink);
                    c.glyph(g, x + 47., y + 16., 32., ink);
                    c.glyph(g, x + 84., y, 64., ink);
                }
            }
        })
        .unwrap();
    save("icons-sheet", &img);
    // The filled tiles, as Search and the Hub draw them.
    let img = r
        .snapshot(900., 560., 2., |c| {
            for (n, look) in LOOKS.into_iter().enumerate() {
                let mut b = Launcher::new(false);
                let p = styled(&mut b, look);
                let y = n as f32 * 112.;
                c.fill(
                    0.,
                    y,
                    900.,
                    112.,
                    0.,
                    if p.light { 0xe9e9ee } else { 0x0b0b0d },
                    1.,
                );
                let _ink = c.pale_scope(p.light);
                for (i, g) in [
                    Volume, Mic, Sun, Moon, Wifi, Bluetooth, BellOff, Airplane, Folder, File,
                    Image, Clock, Reply, Memory, TextScan, Lasso, Shelf, Agents, Gear, Window,
                    Display, Keyboard, Shield, Drive,
                ]
                .into_iter()
                .enumerate()
                {
                    c.widget_icon(g, 12. + i as f32 * 37., y + 12., 28., p, false);
                    c.widget_icon(g, 12. + i as f32 * 37., y + 54., 28., p, true);
                    c.widget_icon(g, 16. + i as f32 * 37., y + 90., 20., p, false);
                }
            }
        })
        .unwrap();
    save("icon-tiles", &img);
}
