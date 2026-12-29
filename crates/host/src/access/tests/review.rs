//! Offline pictures of the keyboard's ring and of the contrast themes, on
//! every surface at once, for a person to look at. Run with
//! `SABLE_REVIEW=<folder> cargo test -p sable --bin sable -- --ignored
//! review_access`. No window is shown and no setting is touched.
use super::*;

const SIZE: (f32, f32) = (1240., 940.);
/// Two of the themes Windows comes with: Night sky and Desert.
pub const NIGHT: ContrastTheme = ContrastTheme {
    window: 0x000000,
    text: 0xffffff,
    highlight: 0xd6b4fd,
    chosen: 0x2b2b2b,
};
pub const DESERT: ContrastTheme = ContrastTheme {
    window: 0xfffaef,
    text: 0x3d3d3d,
    highlight: 0x903909,
    chosen: 0xfff5e3,
};

struct Dress {
    name: &'static str,
    style: InterfaceStyle,
    material: Material,
    contrast: bool,
    theme: Option<ContrastTheme>,
}
const fn dress(name: &'static str, style: InterfaceStyle, material: Material) -> Dress {
    Dress {
        name,
        style,
        material,
        contrast: false,
        theme: None,
    }
}
const DRESSES: [Dress; 10] = {
    use InterfaceStyle::*;
    use Material::*;
    [
        dress("sable-pitch", Sable, PitchObsidian),
        dress("sable-dark", Sable, DarkLiquidGlass),
        dress("sable-light", Sable, LightLiquidGlass),
        dress("sable-glass", Sable, LiquidGlass),
        dress("dither", Dither, PureObsidian),
        dress("dither-light", Dither, LightLiquidGlass),
        dress("focus", Focus, Graphite),
        Dress {
            contrast: true,
            ..dress("increased", Sable, DarkLiquidGlass)
        },
        Dress {
            theme: Some(NIGHT),
            ..dress("theme-night", Sable, LiquidGlass)
        },
        Dress {
            theme: Some(DESERT),
            ..dress("theme-desert", Dither, PitchObsidian)
        },
    ]
};
/// Half of it dark and half bright, with hard edges: the ring has to stand
/// out over both.
fn desktop(c: &Canvas) {
    let (w, h) = SIZE;
    c.linear(
        0.,
        0.,
        w,
        h,
        0.,
        true,
        &[
            (0., 0x10131f, 1.),
            (0.45, 0x35508e, 1.),
            (0.7, 0xe6cfae, 1.),
            (1., 0xf4f1ea, 1.),
        ],
    );
    for i in 0..12 {
        let x = i as f32 * 110.;
        c.fill(x, 0., 16., h, 0., [0x06183f, 0xf6f2e6][i % 2], 0.4)
    }
}
/// The ring on the first element that `pick` takes.
fn ring_on(
    tree: &Tree,
    place: Place,
    f: Frame,
    dock: Option<&Dock>,
    pick: impl Fn(&Element) -> bool,
) -> Ring {
    let e = tree
        .items
        .iter()
        .find(|e| e.reachable() && pick(e))
        .unwrap();
    let keys = Keys::on_element(place, tree, e);
    keys.ring(place, (f.window, f.scale), dock).unwrap()
}
fn plain(w: f32, h: f32) -> Frame {
    Frame {
        window: RECT {
            left: 0,
            top: 0,
            right: w as i32,
            bottom: h as i32,
        },
        scale: 1.,
    }
}

#[test]
#[ignore = "writes pictures to SABLE_STILLS"]
fn review_direct_approval() {
    let dir = std::path::PathBuf::from(std::env::var_os("SABLE_STILLS").unwrap());
    assert!(platform_win::files::allowed(&dir));
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = shell(Some(false));
    let delay = Duration::from_millis(500);
    let body = (1..=12)
        .map(|i| format!("{i}. Compare the two local drafts and save the changes for review.\n"))
        .collect::<String>();
    let request = AgentSession {
        id: "sample".into(),
        harness: AgentHarness::Codex,
        state: AgentStatus::Waiting,
        approval_id: Some("review".into()),
        pending_prompt: Some(format!("{body}Keep the originals.")),
        project: "Studio / Field notes".into(),
        ..Default::default()
    };
    for style in [
        InterfaceStyle::Dither,
        InterfaceStyle::Sable,
        InterfaceStyle::Focus,
    ] {
        for (name, material) in [
            ("dark", Material::PitchObsidian),
            ("light", Material::LightLiquidGlass),
        ] {
            let app = &mut s.app;
            let prefs = &mut app.bar.prefs;
            prefs.interface_style = style;
            prefs.material = material;
            prefs.looks.notch.inherit = true;
            prefs.focus_desktop = true;
            app.layout().unwrap();
            let p = app.palettes[NOTCH];
            let r = &app.renderer;
            let mut n = hub(3);
            App::style_island(
                &mut n,
                &app.bar.prefs,
                app.bar.prefs.accent_on(SurfaceId::Notch),
            );
            n.agents.rows = [request.clone()].into();
            n.agents.approval = Some(island::Approval::new(r, request.clone(), 420., 5, delay));
            let mut n = settled(n);
            let mut now = Instant::now();
            let advance = |a: &mut island::Approval, now: &mut Instant| {
                *now += delay;
                assert!(a.tick(*now));
                if a.enabled(island::Review::Next) {
                    a.turn(true);
                }
            };
            r.snapshot(500., 250., 1., |c| n.draw(c, p)).unwrap();
            n.review_painted(now);
            now += delay;
            assert!(n.agents.approval.as_mut().unwrap().tick(now));
            let first = r.snapshot(500., 250., 1., |c| n.draw(c, p)).unwrap();
            n.agents.approval.as_mut().unwrap().turn(true);
            let waiting = loop {
                let frame = r.snapshot(500., 250., 1., |c| n.draw(c, p)).unwrap();
                n.review_painted(now);
                let a = n.agents.approval.as_mut().unwrap();
                advance(a, &mut now);
                if a.enabled(island::Review::Confirm) {
                    break frame;
                }
            };
            let last = r.snapshot(500., 250., 1., |c| n.draw(c, p)).unwrap();
            let side = &mut app.side_notch;
            (side.away, side.open, side.view, side.always) = (false, true, SideView::Live, true);
            for _ in 0..60 {
                side.update(1. / 60., true);
            }
            let (width, rows) = side.review_size();
            side.set_approval(Some(island::Approval::new(
                r,
                request.clone(),
                width,
                rows,
                delay,
            )));
            for _ in 0..60 {
                side.update(1. / 60., true);
            }
            let (w, h) = side.area();
            let locked = loop {
                let frame = r
                    .snapshot(w, h, 1., |c| side.draw(c, reading(p), side.tint))
                    .unwrap();
                side.review_painted(now);
                let a = side.approval.as_mut().unwrap();
                advance(a, &mut now);
                if a.enabled(island::Review::Confirm) {
                    break frame;
                }
            };
            let edge = r
                .snapshot(w, h, 1., |c| side.draw(c, reading(p), side.tint))
                .unwrap();
            let height = (2. * h).max(780.);
            let sheet = r
                .snapshot(500. + w, height, 1., |c| {
                    c.fill(
                        0.,
                        0.,
                        500. + w,
                        height,
                        0.,
                        if p.light { 0xc6d1e3 } else { 0x31364c },
                        1.,
                    );
                    let top = (height - 750.) / 4.;
                    c.image(&first, 0., top, 500., 250.);
                    c.image(&waiting, 0., 2. * top + 250., 500., 250.);
                    c.image(&last, 0., 3. * top + 500., 500., 250.);
                    c.image(&locked, 500., 0., w, h);
                    c.image(&edge, 500., height - h, w, h);
                })
                .unwrap();
            let path = dir.join(format!("approval-{style:?}-{name}.png"));
            std::fs::write(path, render::encode_png(&sheet).unwrap()).unwrap();
            if style == InterfaceStyle::Sable {
                for (example, harness, input) in [
                    (
                        "edit",
                        AgentHarness::Claude,
                        serde_json::json!({
                            "tool_name":"Edit",
                            "tool_input":{
                                "file_path":r"C:\Studio\notes.txt",
                                "old_string":"Meet on Monday.",
                                "new_string":"Meet on Tuesday."
                            }
                        }),
                    ),
                    (
                        "reason",
                        AgentHarness::Codex,
                        serde_json::json!({
                            "tool_name":"Bash",
                            "tool_input":{
                                "command":"cargo test --locked",
                                "description":"Run the tests for this project?"
                            }
                        }),
                    ),
                ] {
                    let row = AgentSession {
                        harness,
                        project: "Studio".into(),
                        pending_prompt: Some(platform_win::agents::hooks::permission_text(
                            harness, &input,
                        )),
                        ..request.clone()
                    };
                    n.agents.rows = [row.clone()].into();
                    n.agents.approval = Some(island::Approval::new(r, row.clone(), 420., 5, delay));
                    side.set_approval(Some(island::Approval::new(r, row, width, rows, delay)));
                    let draw = |n: &Island, side: &side::Side| {
                        let top = r.snapshot(500., 250., 1., |c| n.draw(c, p)).unwrap();
                        let edge = r
                            .snapshot(w, h, 1., |c| side.draw(c, reading(p), side.tint))
                            .unwrap();
                        r.snapshot(500. + w, h, 1., |c| {
                            c.fill(
                                0.,
                                0.,
                                500. + w,
                                h,
                                0.,
                                if p.light { 0xc6d1e3 } else { 0x31364c },
                                1.,
                            );
                            c.image(&top, 0., (h - 250.) / 2., 500., 250.);
                            c.image(&edge, 500., 0., w, h);
                        })
                        .unwrap()
                    };
                    draw(&n, side);
                    n.review_painted(now);
                    side.review_painted(now);
                    now += delay;
                    for a in [&mut n.agents.approval, &mut side.approval] {
                        let a = a.as_mut().unwrap();
                        assert!(a.tick(now) && a.enabled(island::Review::Confirm));
                    }
                    let path = dir.join(format!("approval-{example}-Sable-{name}.png"));
                    std::fs::write(path, render::encode_png(&draw(&n, side)).unwrap()).unwrap();
                }
            }
        }
    }
}
#[test]
#[ignore = "writes pictures to SABLE_REVIEW"]
fn review_access() {
    let Some(dir) = std::env::var_os("SABLE_REVIEW").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let mut s = shell(Some(false));
    for d in &DRESSES {
        let sheet = sheet(&mut s, d);
        let png = render::encode_png(&sheet).unwrap();
        std::fs::write(dir.join(format!("access-{}.png", d.name)), png).unwrap();
        if d.theme.is_some() || d.contrast {
            for (name, sheet) in [("voice", voice_sheet(&s)), ("search", search_sheet(&s))] {
                let png = render::encode_png(&sheet).unwrap();
                std::fs::write(dir.join(format!("{name}-{}.png", d.name)), png).unwrap()
            }
        }
    }
}
/// The tools under a capture, with the keyboard on the second.
#[test]
#[ignore = "writes pictures to SABLE_REVIEW"]
fn review_capture() {
    use capture::{
        frame::{Frame, Monitor, Rect, Win},
        overlay::{still, Intent, Mods, Scene},
    };
    let Some(dir) = std::env::var_os("SABLE_REVIEW").map(std::path::PathBuf::from) else {
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let (r, _) = headless(16, 16).unwrap();
    let (w, h) = (900, 380);
    let desk = r.snapshot(w as f32, h as f32, 1., desktop).unwrap();
    let area = |l, t, r, b| Rect { l, t, r, b };
    let rect = area(0, 0, w, h);
    let screen = Monitor {
        rect,
        work: rect,
        scale: 1.,
        hmon: 0,
    };
    let win = Win {
        rect: area(120, 40, 780, 260),
        title: "Notes".into(),
    };
    for (name, theme) in [
        ("own", None),
        ("night", Some(NIGHT)),
        ("desert", Some(DESERT)),
    ] {
        capture::gfx::set_theme(theme);
        let (screens, wins) = (vec![screen.clone()], vec![win.clone()]);
        let mut scene = Scene::new(screens, wins, Intent::Capture, 300, 100);
        if let Some(t) = theme {
            scene.look.skin = scene.look.skin.themed(t);
            scene.look.how = render::Manner::new(&scene.look.skin, &Default::default(), false);
            scene.look.hue = t.highlight
        }
        let still = |scene: &Scene, step: &str| {
            let frame = Frame::new(rect, desk.pixels.clone()).unwrap();
            let png = render::encode_png(&still(scene, &frame).unwrap()).unwrap();
            std::fs::write(dir.join(format!("capture-{name}-{step}.png")), png).unwrap()
        };
        still(&scene, "aim");
        let plain = Mods {
            shift: false,
            alt: false,
        };
        for key in [VK_RETURN, VK_RIGHT, VK_RIGHT] {
            scene.key(key.0, plain);
        }
        still(&scene, "tools")
    }
    capture::gfx::set_theme(None)
}
/// The views with the most light in them: the voice states, the player, the
/// Shelf, the tray and the cards.
fn voice_sheet(s: &Shell) -> Image {
    let (app, r) = (&s.app, &s.app.renderer);
    r.set_theme(app.theme);
    let hue = app
        .theme
        .map_or(app.bar.prefs.accent.ramp().live, |t| t.highlight);
    let mut player = hub(0);
    track(&mut player);
    player.alternate_hub = true;
    let mut rest = Island {
        rest_width: 132.,
        ..Default::default()
    };
    rest.readout.time = "9:41".into();
    rest.readout.temp = "72°".into();
    let views = voices()
        .into_iter()
        .chain([player, hub(1), hub(4), rest])
        .map(|mut n| {
            App::style_island(&mut n, &app.bar.prefs, hue);
            settled(n)
        })
        .collect::<Vec<_>>();
    let notches: Vec<Image> = views
        .iter()
        .map(|n| {
            r.snapshot(500., 250., 1., |c| n.draw(c, app.palettes[NOTCH]))
                .unwrap()
        })
        .collect();
    let cards: Vec<Image> = cards_review::cards(&app.bar.prefs)
        .into_iter()
        .map(|mut card| {
            (card.x, card.y) = (menu::PAD, menu::PAD);
            card.reveal = Spring::new(1.);
            r.snapshot(344., 400., 1., |c| card.draw(c, hue)).unwrap()
        })
        .collect();
    r.set_theme(None);
    r.snapshot(1240., 1160., 1., |c| {
        desktop(c);
        for (i, n) in notches.iter().enumerate() {
            let (x, y) = ((i % 3) as f32 * 410. - 40., (i / 3) as f32 * 252.);
            c.image(n, x, y, 500., 250.)
        }
        for (i, card) in cards.iter().enumerate() {
            c.image(card, 20. + 400. * i as f32, 756., 344., 400.)
        }
    })
    .unwrap()
}
fn search_sheet(s: &Shell) -> Image {
    let (app, r) = (&s.app, &s.app.renderer);
    r.set_theme(app.theme);
    let mut views = Vec::new();
    for (layout, preview) in [
        (SearchLayout::Streamlined, false),
        (SearchLayout::Classic, true),
    ] {
        let mut bar = found(layout);
        bar.hue = app.theme.map_or(app.bar.hue, |t| t.highlight);
        bar.preview = preview;
        bar.select(1);
        while bar.update(1. / 60., true) {}
        let (w, h) = (bar.width() + 40., bar.height() + 40.);
        views.push(
            r.snapshot(w, h, 1., |c| bar.draw(c, app.palettes[SEARCH]))
                .unwrap(),
        )
    }
    r.set_theme(None);
    let w = views.iter().map(|v| v.width).max().unwrap_or(1) as f32;
    let h: u32 = views.iter().map(|v| v.height).sum();
    r.snapshot(w, h as f32, 1., |c| {
        desktop(c);
        let mut y = 0.;
        for v in &views {
            c.image(v, 0., y, v.width as f32, v.height as f32);
            y += v.height as f32
        }
    })
    .unwrap()
}
fn sheet(s: &mut Shell, d: &Dress) -> Image {
    let prefs = &mut s.app.bar.prefs;
    prefs.interface_style = d.style;
    // The Notch too, which stays obsidian until it is given its own look.
    prefs.material = d.material;
    prefs.looks.notch.inherit = true;
    prefs.focus_desktop = true;
    prefs.increase_contrast = d.contrast;
    prefs.show_clock = true;
    s.app.theme = d.theme;
    s.app.layout().unwrap();
    s.app.side.shown = true;
    let app = &mut s.app;
    let (r, p) = (&app.renderer, app.palettes);
    let hue = |i: usize| match d.theme {
        Some(t) => t.highlight,
        None => app.bar.prefs.accent_on(SURFACES[i]),
    };
    let mut parts: Vec<(Image, f32, f32)> = Vec::new();
    let mut paint = |x: f32, y: f32, f: Frame, draw: &dyn Fn(&Canvas)| {
        let (w, h) = f.area();
        parts.push((r.snapshot(w, h, 1., draw).unwrap(), x, y))
    };

    let mut dock = dock_with(&app.bar.prefs);
    dock.accent = hue(DOCK);
    let f = plain(dock::WIDTH, dock::HEIGHT);
    let around = Around::default();
    let tree = dock_list(&dock, f, &around);
    let app_tile = |e: &Element| e.name.starts_with("Editor");
    let at = tree.items.iter().find(|e| app_tile(e)).unwrap().point.x;
    dock.hover = Some(at as f32);
    for _ in 0..120 {
        dock.update(1. / 60., true);
    }
    let ring = ring_on(&tree, Place::Dock(0), f, Some(&dock), app_tile);
    paint(30., SIZE.1 - dock::HEIGHT, f, &|c| {
        dock.draw(c, p[DOCK], "9:41 AM");
        draw_ring(c, p[DOCK], hue(DOCK), ring, None)
    });

    let f = plain(500., 260.);
    let of = |name: &'static str| move |e: &Element| e.name.starts_with(name);
    for (tab, x, name) in [(0, 0., "Hub"), (2, 480., "Volume"), (3, 0., "Review")] {
        let mut n = hub(tab);
        App::style_island(&mut n, &app.bar.prefs, hue(NOTCH));
        let n = settled(n);
        // The slider, not the icon that opens Search.
        let tree = notch_list(&n, f);
        let slider = |e: &Element| tab != 2 || e.part == Part::Slider;
        let pick = |e: &Element| of(name)(e) && slider(e);
        let ring = ring_on(&tree, Place::Notch(0), f, None, pick);
        let y = if tab == 3 { 250. } else { 0. };
        paint(x, y, f, &|c| {
            n.draw(c, p[NOTCH]);
            draw_ring(c, p[NOTCH], hue(NOTCH), ring, Some(notch_shape(&n)))
        });
    }

    app.side_notch.items = [side::Tone::Waiting, side::Tone::Working, side::Tone::Done]
        .into_iter()
        .enumerate()
        .map(|(i, tone)| side::Item {
            tone,
            title: [
                "Review the migration",
                "Refactor the renderer",
                "Write notes",
            ][i]
                .into(),
            detail: "Claude · sable".into(),
            brand: Some(Brand::Claude),
            target: side::Target::Agent(i),
            ..Default::default()
        })
        .collect();
    let n = &mut app.side_notch;
    (n.away, n.open, n.view) = (false, true, SideView::Live);
    n.tint = hue(NOTCH);
    n.over = Some(side::Hit::Row(1));
    for _ in 0..240 {
        n.update(1. / 60., true);
    }
    let n = &app.side_notch;
    let f = plain(n.area().0, n.area().1);
    let tree = side_list(n, f);
    let ring = ring_on(&tree, Place::Side, f, None, of("Refactor"));
    let (x, y, w, h, _) = n.shape();
    let skin = island::paper::reading(p[NOTCH].reading_surface(), DIM);
    paint(960., -60., f, &|c| {
        n.draw(c, skin, n.tint);
        draw_ring(c, skin, n.tint, ring, Some(Ring { x, y, w, h }))
    });

    let mut m = menu::Menu::new(menu::suite_items(1), None, 0);
    m.selected = 1;
    (m.x, m.y) = (12., 12.);
    for _ in 0..120 {
        m.update(1. / 60., true);
    }
    paint(500., 250., plain(330., m.height() + 24.), &|c| {
        m.draw_accent(c, hue(MENU))
    });

    let tiles = ["Draft", "Notes"]
        .iter()
        .enumerate()
        .map(|(i, t)| window_preview::Tile::sample(t, (1600, 900), i == 1))
        .collect();
    let edges = (200., 184., 148.);
    let mut card = window_preview::Card::new("Editor".into(), None, tiles, edges, 900.);
    (card.hover, card.keyed) = (Some(window_preview::Spot::Tile(1)), true);
    let f = plain(card.layout.w + 24., card.layout.h + 24.);
    let ring = card.ring().unwrap();
    paint(20., 520., f, &|c| {
        let pose = window_preview::Pose::rest(&card, 12., 12., card.layout.w / 2.);
        card.draw_base(c, p[MENU], pose);
        let picture = |c: &Canvas, _: usize, r: window_preview::Rect| {
            c.fill(r.x, r.y, r.w, r.h, 0., 0x3f6ea8, 1.)
        };
        card.draw_over(c, p[MENU], pose, Some(&picture));
        c.local(12., 12., 1., || {
            let (w, h) = (card.layout.w, card.layout.h);
            let within = Ring { x: 0., y: 0., w, h };
            draw_ring(c, p[MENU], p[MENU].widget_accent, ring, Some(within))
        })
    });

    // What is behind the shell is not the shell's to colour.
    r.set_theme(None);
    r.snapshot(SIZE.0, SIZE.1, 1., |c| {
        desktop(c);
        for (image, x, y) in &parts {
            c.image(image, *x, *y, image.width as f32, image.height as f32)
        }
    })
    .unwrap()
}
