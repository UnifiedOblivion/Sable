//! Pictures of the Side Notch drawn offscreen, for looking at: every view and
//! state in the three styles, and strips of its motion. Give the path of the
//! first in `SABLE_SIDE_SHEET`, and a scale other than 1 in
//! `SABLE_SIDE_SCALE`:
//! `cargo test --locked -p sable --bin sable -- --ignored side_notch_sheet`
use super::tests::settle;
use super::*;

/// The surface and the settings of one style on one material.
pub(super) fn skin(material: Material, style: InterfaceStyle) -> (Palette, Preferences) {
    let prefs = Preferences {
        interface_style: style,
        ..Default::default()
    };
    let look = Look {
        material,
        ..Default::default()
    };
    let hue = accent(material);
    (
        reading(Palette::for_preferences(look, true, &prefs, hue)),
        prefs,
    )
}
fn accent(material: Material) -> u32 {
    if matches!(material, Material::LightLiquidGlass) {
        0x5b3fc4
    } else {
        VIOLET
    }
}
/// Set a Side Notch up as `style_side` does.
pub(super) fn dress(n: &mut Side, skin: &Palette, prefs: &Preferences) {
    n.tint = if skin.light { 0x5b3fc4 } else { VIOLET };
    n.signal = SignalStyle::from_prefs(prefs, n.tint);
    n.shine = if prefs.increase_contrast {
        0.
    } else {
        prefs.signal_glow
    };
    n.manner = Manner::new(skin, prefs, false);
    n.dither = prefs.dither();
    n.points = prefs.matrix_numerals();
    n.calm = prefs.balanced_motion;
    n.change = skin.view_change(prefs.view_change);
}
fn agent(key: u64, tone: Tone, title: &str, doing: &str, minutes: u64) -> Item {
    Item {
        key,
        tone,
        title: title.into(),
        detail: "Claude Code · sable".into(),
        place: "sable".into(),
        brand: Some(Brand::T3Code),
        target: Target::Agent(key as usize),
        doing: doing.into(),
        since: if minutes > 0 {
            1_000_000 - minutes * 60
        } else {
            0
        },
        ..Default::default()
    }
}
/// A working morning: one agent waits, one has failed, three are at work,
/// one has just finished and a timer runs.
fn busy() -> Vec<Item> {
    use crate::side::Tone::{Done, Failed, Waiting, Working};
    let kid = |tone, title: &str| Kid {
        tone,
        title: title.into(),
    };
    let mut items = vec![
        agent(1, Waiting, "Review the migration", "", 4),
        agent(2, Working, "Refactor the renderer", "Editing gauges.rs", 26),
        agent(
            3,
            Working,
            "Work out why the export drops the last frame on slow drives",
            "Running the tests",
            63,
        ),
        agent(
            4,
            Working,
            "Draw the store page",
            "Reading the brand notes",
            7,
        ),
        agent(5, Failed, "Deploy the preview", "", 0),
        agent(6, Done, "Write the release notes", "", 0),
    ];
    items[0].asks = true;
    items[0].wants = "May I run the migration on the local database?".into();
    items[1].kids = vec![
        kid(Working, "Check the lexer"),
        kid(Working, "Compare the pictures"),
    ];
    items[3].brand = Some(Brand::Cursor);
    items[3].detail = "Cursor · storefront".into();
    items[3].place = "storefront".into();
    items[4].brand = Some(Brand::Codex);
    items[4].detail = "Codex · storefront".into();
    items[5].fresh = true;
    // What has failed is listed before what goes well.
    items[1..5].rotate_right(1);
    items
}
fn timer() -> Item {
    Item {
        key: 90,
        tone: Tone::Timer,
        title: "Tea".into(),
        detail: "5:00 countdown".into(),
        target: Target::Timer(1, 1_000_194_000, 300_000),
        ..Default::default()
    }
}
fn sample(items: Vec<Item>, skin: &Palette, prefs: &Preferences) -> Side {
    let mut n = Side {
        items,
        away: false,
        reveal: Spring::new(1.),
        now_ms: 1_000_000_000,
        time: 0.42,
        ..Default::default()
    };
    dress(&mut n, skin, prefs);
    (n.asked, n.room) = (280., 280.);
    n.learn(&headless(16, 16).unwrap().0);
    n.update(0., true);
    n
}
fn opened(mut n: Side, view: SideView) -> Side {
    n.turn_to(view);
    n.links = views::preview(view);
    n.lay();
    settle(&mut n);
    n
}
/// What the desktop behind it looks like.
fn desktop(c: &Canvas, (x, y, w, h): (f32, f32, f32, f32), pale: bool) {
    let (a, b) = if pale {
        (0xd9e2ee, 0x9fb2cf)
    } else {
        (0x2c3a52, 0x5a4a68)
    };
    c.linear(x, y, w, h, 0., false, &[(0., a, 1.), (1., b, 1.)])
}
struct Sheet {
    r: Renderer,
    path: std::path::PathBuf,
    scale: f32,
}
impl Sheet {
    fn save(&self, name: &str, (w, h): (f32, f32), draw: impl FnOnce(&Canvas)) {
        let image = self.r.snapshot(w, h, self.scale, draw).unwrap();
        self.write(name, &image)
    }
    fn write(&self, name: &str, image: &Image) {
        let mut path = self.path.clone();
        path.set_extension(name);
        std::fs::write(path, encode_png(image).unwrap()).unwrap()
    }
    /// The pixels of a picture as they are, `times` as large.
    fn magnified(&self, name: &str, (w, h): (f32, f32), times: usize, draw: impl FnOnce(&Canvas)) {
        let small = self.r.snapshot(w, h, self.scale, draw).unwrap();
        let (sw, sh) = (small.width as usize, small.height as usize);
        let mut pixels = vec![0; sw * sh * times * times * 4];
        for y in 0..sh * times {
            for x in 0..sw * times {
                let from = (y / times * sw + x / times) * 4;
                let to = (y * sw * times + x) * 4;
                pixels[to..to + 4].copy_from_slice(&small.pixels[from..from + 4])
            }
        }
        let large = Image {
            width: (sw * times) as u32,
            height: (sh * times) as u32,
            pixels,
        };
        self.write(name, &large)
    }
}
const WIDE: f32 = W + 44.;
fn put(c: &Canvas, n: &Side, skin: Palette, at: (f32, f32)) {
    c.local(at.0, at.1, 1., || {
        c.clip(0., 0., WIDE, TALLEST, || n.draw(c, skin, n.tint))
    })
}

/// Three materials, and whether the desktop behind each is a pale one.
type Materials = [(Material, bool); 3];
const LOOKS: [(&str, InterfaceStyle, Materials); 3] = [
    (
        "sable",
        InterfaceStyle::Sable,
        [
            (Material::DarkLiquidGlass, false),
            (Material::LightLiquidGlass, true),
            (Material::LiquidGlass, false),
        ],
    ),
    (
        "dither",
        InterfaceStyle::Dither,
        [
            (Material::DarkLiquidGlass, false),
            (Material::PitchObsidian, false),
            (Material::LightLiquidGlass, true),
        ],
    ),
    (
        "focus",
        InterfaceStyle::Focus,
        [
            (Material::PitchObsidian, false),
            (Material::DarkLiquidGlass, false),
            (Material::LightLiquidGlass, true),
        ],
    ),
];

#[test]
#[ignore]
fn side_notch_sheet() {
    let Some(path) = std::env::var_os("SABLE_SIDE_SHEET") else {
        return;
    };
    let scale = std::env::var("SABLE_SIDE_SCALE")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(1.);
    let (r, _) = headless(16, 16).unwrap();
    let sheet = Sheet {
        r,
        path: path.into(),
        scale,
    };
    for (name, style, materials) in LOOKS {
        views_sheet(&sheet, name, style, materials)
    }
    contrasts(&sheet);
    rails(&sheet);
    states(&sheet);
    films(&sheet);
}
/// Ask's row in every state it has, in the three styles and in a contrast
/// theme. It takes `SABLE_SIDE_SHEET` as the sheet of everything does.
#[test]
#[ignore]
fn side_notch_asks() {
    let Some(path) = std::env::var_os("SABLE_SIDE_SHEET") else {
        return;
    };
    let (r, _) = headless(16, 16).unwrap();
    let sheet = Sheet {
        r,
        path: path.into(),
        scale: 1.,
    };
    const TALL: f32 = 330.;
    let deeds = super::tests::deeds();
    let row = |c: &Canvas, (skin, prefs): (Palette, Preferences), y: f32| {
        for (k, (name, steps)) in deeds.iter().enumerate() {
            let mut items = busy();
            items.truncate(2);
            items.insert(0, ask_item(steps));
            let mut n = opened(sample(items, &skin, &prefs), SideView::Live);
            n.over = (*name == "may").then_some(Hit::Choose(0, 1));
            settle(&mut n);
            c.clip(WIDE * k as f32, y, WIDE, TALL, || {
                put(c, &n, skin, (WIDE * k as f32, y - n.panel_top() + 20.))
            })
        }
    };
    let wide = WIDE * deeds.len() as f32;
    for (name, style, materials) in LOOKS {
        sheet.r.set_tools(&skin(materials[0].0, style).1);
        sheet.save(&format!("ask-{name}.png"), (wide, 3. * TALL), |c| {
            for (i, (material, pale)) in materials.into_iter().enumerate() {
                let y = TALL * i as f32;
                desktop(c, (0., y, wide, TALL), pale);
                row(c, skin(material, style), y)
            }
        })
    }
}
/// The four views and the strip at rest, in one style.
fn views_sheet(sheet: &Sheet, name: &str, style: InterfaceStyle, looks: Materials) {
    let size = (2. * 60. + 4. * WIDE, 3. * TALLEST);
    sheet.r.set_tools(&skin(looks[0].0, style).1);
    sheet.save(&format!("{name}.png"), size, |c| {
        for (row, (material, pale)) in looks.into_iter().enumerate() {
            let y = TALLEST * row as f32;
            desktop(c, (0., y, size.0, TALLEST), pale);
            views(c, skin(material, style), y)
        }
    })
}
fn views(c: &Canvas, (skin, prefs): (Palette, Preferences), y: f32) {
    let fresh = || sample(busy(), &skin, &prefs);
    put(c, &fresh(), skin, (0., y));
    put(c, &sample(vec![], &skin, &prefs), skin, (60., y));
    for (k, &view) in SideView::ALL.iter().enumerate() {
        let mut n = opened(fresh(), view);
        if view == SideView::Tools {
            n.over = Some(Hit::Row(1));
            settle(&mut n)
        }
        put(c, &n, skin, (120. + WIDE * k as f32, y))
    }
}
/// More contrast, and two of the contrast themes Windows comes with.
fn contrasts(sheet: &Sheet) {
    const NIGHT: ContrastTheme = ContrastTheme {
        window: 0x000000,
        text: 0xffffff,
        highlight: 0xd6b4fd,
        chosen: 0x2b2b2b,
    };
    const DESERT: ContrastTheme = ContrastTheme {
        window: 0xfffaef,
        text: 0x3d3d3d,
        highlight: 0x903909,
        chosen: 0xfff5e3,
    };
    let size = (2. * 60. + 4. * WIDE, TALLEST);
    for (name, theme) in [
        ("more", None),
        ("night", Some(NIGHT)),
        ("desert", Some(DESERT)),
    ] {
        let (_, mut prefs) = skin(Material::DarkLiquidGlass, InterfaceStyle::Dither);
        prefs.increase_contrast = true;
        let look = Look {
            material: Material::DarkLiquidGlass,
            ..Default::default()
        };
        let own = Palette::for_preferences(look, true, &prefs, VIOLET);
        let skin = reading(theme.map_or(own, |t| own.themed(t)));
        sheet.r.set_tools(&prefs);
        sheet.r.set_theme(theme);
        sheet.save(&format!("contrast-{name}.png"), size, |c| {
            {
                let _own = c.own_colours();
                desktop(c, (0., 0., size.0, size.1), false)
            }
            views(c, (skin, prefs.clone()), 0.)
        });
        sheet.r.set_theme(None)
    }
}
/// The strip at rest, six times as large: each style, both edges.
fn rails(sheet: &Sheet) {
    let (w, h) = (44., 230.);
    sheet.magnified("rails.png", (w * 9., h), 4, |c| {
        for (k, (_, style, materials)) in LOOKS.into_iter().enumerate() {
            for (j, (material, pale)) in materials.into_iter().enumerate() {
                let (skin, prefs) = skin(material, style);
                let x = w * (k * 3 + j) as f32;
                desktop(c, (x, 0., w, h), pale);
                let mut items = busy();
                items.push(timer());
                items.push(agent(8, Tone::Done, "Old", "", 0));
                let mut n = sample(items, &skin, &prefs);
                n.right = j == 2;
                let left = if n.right { x + w - n.width() } else { x };
                c.clip(x, 0., w, h, || {
                    c.local(left, h / 2. - n.mid, 1., || n.draw(c, skin, n.tint))
                })
            }
        }
    })
}
/// The states a picture of a good day leaves out.
fn states(sheet: &Sheet) {
    let size = (5. * WIDE, 3. * TALLEST);
    let (skin, prefs) = skin(Material::DarkLiquidGlass, InterfaceStyle::Dither);
    sheet.r.set_tools(&prefs);
    sheet.save("states.png", size, |c| {
        desktop(c, (0., 0., size.0, size.1), false);
        let empty = |view, lack| {
            let mut n = sample(vec![], &skin, &prefs);
            n.turn_to(view);
            n.lack = lack;
            n.lay();
            settle(&mut n);
            n
        };
        let live = || opened(sample(busy(), &skin, &prefs), SideView::Live);
        let with = |change: &dyn Fn(&mut Side)| {
            let mut n = live();
            change(&mut n);
            n.lay();
            settle(&mut n);
            n
        };
        let typed = |view, words: &str| {
            let mut n = opened(sample(busy(), &skin, &prefs), view);
            n.typing = true;
            n.fields[usize::from(view == SideView::Notes)].text = words.into();
            n.wrap_field(&sheet.r);
            settle(&mut n);
            n
        };
        let research = |step| {
            let mut n = sample(busy(), &skin, &prefs);
            n.items.remove(1);
            n.items.truncate(2);
            n.items.push(research_item("Which paper folds best?", step));
            n.items.push(timer());
            n.step = step;
            opened(n, SideView::Live)
        };
        let panels = [
            empty(SideView::Live, None),
            empty(SideView::Live, Some(Lack::First)),
            empty(SideView::Live, Some(Lack::Cut)),
            empty(SideView::Ask, None),
            empty(SideView::Ask, Some(Lack::Key)),
            empty(SideView::Notes, None),
            research(Some(voice::research::Step::Found(6))),
            with(&|n| {
                n.right = true;
                n.pinned = true;
                n.over = Some(Hit::Row(2))
            }),
            with(&|n| {
                (n.asked, n.room) = (236., 236.);
                n.limit = 2;
                n.over = Some(Hit::Decide(0, true));
                n.page.nudge(true);
            }),
            with(&|n| {
                n.items.iter_mut().for_each(|i| i.asks = false);
                n.lack = Some(Lack::Cut);
                n.over = Some(Hit::Row(0))
            }),
            typed(
                SideView::Ask,
                "Which of the papers we looked at folds best, and how heavy is it?",
            ),
            typed(SideView::Notes, "Order more ink"),
            {
                let mut n = opened(sample(busy(), &skin, &prefs), SideView::Tools);
                n.clock = Some((1, 1_001_122_000, 1_500_000));
                n.over = Some(Hit::Halt);
                settle(&mut n);
                n
            },
            {
                let mut n = sample(busy(), &skin, &prefs);
                n.over = Some(Hit::Tab);
                n.drag = Some((0, 0.5, true));
                settle(&mut n);
                n
            },
            {
                let mut n = opened(sample(busy(), &skin, &prefs), SideView::Notes);
                n.fields[1].failed = true;
                n.over = Some(Hit::Row(1));
                settle(&mut n);
                n
            },
        ];
        for (i, n) in panels.iter().enumerate() {
            put(
                c,
                n,
                skin,
                (WIDE * (i % 5) as f32, TALLEST * (i / 5) as f32),
            )
        }
    })
}
/// The Side Notch for `crate::pixels`, drawn as the shell draws it: at rest
/// over a picture of what stands still, and whole while it moves.
pub fn pixels(
    r: &Renderer,
    (style, material, scale): (InterfaceStyle, Material, f32),
    book: &mut crate::pixels::Book,
) {
    let (skin, prefs) = skin(material, style);
    r.set_tools(&prefs);
    let mut n = sample(busy(), &skin, &prefs);
    let bounds = RECT {
        left: 0,
        top: 0,
        right: (n.width() * scale).round() as i32,
        bottom: (n.high * scale).round() as i32,
    };
    let hue = n.tint;
    let mut cache = None;
    let mut rest = |name: &str, n: &mut Side| {
        r.frame_with_overlay(
            &mut cache,
            bounds,
            scale,
            n.overlay_box(),
            |c| n.draw_base(c, skin, hue),
            |c| n.draw_overlay(c, skin, hue),
        )
        .unwrap();
        book.still(name, bounds, &cache);
        for i in 0..6 {
            n.breathe(1. / 15., false);
            let key = (!n.open).then(|| n.marks());
            let draw = |c: &Canvas| n.draw_overlay(c, skin, hue);
            r.patch_cycle(&mut cache, bounds, scale, key, draw)
                .unwrap()
                .unwrap();
            book.frame(name, i, bounds, &cache)
        }
    };
    rest("side-tab", &mut n);
    rest(
        "side-live",
        &mut opened(sample(busy(), &skin, &prefs), SideView::Live),
    );
    let mut whole = None;
    for &view in SideView::ALL {
        let n = opened(sample(busy(), &skin, &prefs), view);
        r.frame(&mut whole, bounds, scale, |c| n.draw(c, skin, hue))
            .unwrap();
        book.still(&format!("side-{view:?}").to_lowercase(), bounds, &whole)
    }
    if !book.films {
        return;
    }
    let mut film = |name: &str, n: &mut Side| {
        for i in 0..20 {
            n.update(1. / 60., false);
            n.breathe(1. / 60., false);
            r.frame(&mut whole, bounds, scale, |c| n.draw(c, skin, hue))
                .unwrap();
            book.frame(name, i, bounds, &whole)
        }
    };
    n.turn_to(SideView::Live);
    film("side-opens", &mut n);
    n.open = false;
    film("side-shuts", &mut n)
}
/// Twelve frames each: the way open, a change of view, a sign that turns into
/// the next, and rows that change places.
fn films(sheet: &Sheet) {
    let (skin, prefs) = skin(Material::DarkLiquidGlass, InterfaceStyle::Dither);
    sheet.r.set_tools(&prefs);
    let fresh = || sample(busy(), &skin, &prefs);
    let film = |name: &str, mut n: Side, every: usize, start: &dyn Fn(&mut Side)| {
        let size = (6. * WIDE, 2. * TALLEST);
        sheet.save(&format!("film-{name}.png"), size, |c| {
            desktop(c, (0., 0., size.0, size.1), false);
            start(&mut n);
            for i in 0..12 {
                for _ in 0..every {
                    n.update(1. / 60., false);
                    n.breathe(1. / 60., false);
                }
                put(
                    c,
                    &n,
                    skin,
                    (WIDE * (i % 6) as f32, TALLEST * (i / 6) as f32),
                )
            }
        })
    };
    film("open", fresh(), 1, &|n| n.turn_to(SideView::Live));
    let mut right = fresh();
    right.right = true;
    film("right", right, 1, &|n| n.turn_to(SideView::Live));
    film("shut", opened(fresh(), SideView::Live), 1, &|n| {
        n.open = false
    });
    film("view", opened(fresh(), SideView::Live), 2, &|n| {
        n.turn_to(SideView::Notes);
        n.links = views::preview(SideView::Notes);
        n.lay()
    });
    let change = |n: &mut Side| {
        let mut items = n.items.clone();
        items[2].tone = Tone::Done;
        items[2].fresh = true;
        items[2].kids.clear();
        items[3].tone = Tone::Waiting;
        items[3].wants = "Which drive is slow?".into();
        let done = items.remove(2);
        items.insert(4, done);
        items.swap(1, 2);
        n.set_items(items);
    };
    film("change", opened(fresh(), SideView::Live), 3, &change);
    let (w, h) = (60., 220.);
    let mut n = fresh();
    sheet.magnified("film-sign.png", (12. * w, h), 2, |c| {
        desktop(c, (0., 0., 12. * w, h), false);
        change(&mut n);
        for i in 0..12 {
            let at = w * i as f32;
            c.clip(at, 0., w, h, || {
                c.local(at, h / 2. - n.mid, 1., || n.draw(c, skin, n.tint))
            });
            for _ in 0..3 {
                n.update(1. / 60., false);
                n.breathe(1. / 60., false);
            }
        }
    })
}
