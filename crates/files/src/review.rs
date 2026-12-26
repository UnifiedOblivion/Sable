//! Pictures of the whole window to look at, in every style, on a drawn
//! desktop. They are made from a folder that exists nowhere.
use crate::{tests::*, *};
use platform_win::{
    contrast::ContrastTheme,
    listing::{kind, now_ticks, Drive, DriveKind, Home, Used},
};
use render::{InterfaceStyle, Material, Preferences, SurfaceId};
mod below;
mod everyone;
mod groups;
mod moving;
mod names;
mod preview;

const HOUR: i64 = 36_000_000_000;
const DIR: u32 = 0x10;

/// A project as people have them: folders, long names, every kind of file.
pub(crate) fn project() -> Vec<(&'static str, u64, i64, u32)> {
    let ago = |hours: i64| now_ticks() - hours * HOUR;
    vec![
        (".git", 0, ago(1), DIR | 2),
        ("assets", 0, ago(3), DIR),
        ("crates", 0, ago(1), DIR),
        ("docs", 0, ago(30), DIR),
        ("installer", 0, ago(24 * 12), DIR),
        ("site", 0, ago(24 * 40), DIR),
        ("target", 0, ago(2), DIR),
        ("ui", 0, ago(26), DIR),
        (".gitattributes", 164, ago(24 * 200), 0),
        (".gitignore", 412, ago(24 * 60), 0),
        (
            "Annual report 2025, final version with comments from everyone.docx",
            2_483_112,
            ago(24 * 9),
            0,
        ),
        ("Cargo.lock", 98_304, ago(5), 0),
        ("Cargo.toml", 2_214, ago(5), 0),
        ("CHANGELOG.md", 48_120, ago(28), 0),
        ("Desert at dawn.jpg", 6_912_004, ago(24 * 500), 0),
        ("Interview, second take.mp4", 1_842_330_112, ago(24 * 3), 0),
        ("LICENSE", 1_078, ago(24 * 700), 0),
        ("Quarterly numbers.xlsx", 318_422, ago(49), 0),
        ("README.md", 9_310, ago(4), 0),
        ("rust-toolchain.toml", 88, ago(24 * 90), 0),
        ("Theme for strings.mp3", 8_412_990, ago(24 * 33), 0),
        (
            "Zeichnung für Köln (überarbeitet).pdf",
            1_204_331,
            ago(24 * 20),
            0,
        ),
        ("backup 2026-12-01.zip", 734_003_200, ago(24 * 22), 0),
        ("build.ps1", 1_902, ago(24 * 2), 0),
        ("notes.txt", 0, ago(0), 0),
        ("setup.exe", 24_117_248, ago(24 * 6), 0),
        ("vector mark.svg", 3_401, ago(24 * 51), 0),
    ]
}
pub(crate) struct Look {
    pub name: &'static str,
    pub style: InterfaceStyle,
    pub material: Material,
    /// One of Windows' contrast themes.
    pub theme: Option<ContrastTheme>,
}
const fn look(name: &'static str, style: InterfaceStyle, material: Material) -> Look {
    Look {
        name,
        style,
        material,
        theme: None,
    }
}
/// Two of the themes Windows comes with, one dark and one pale.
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
pub(crate) const LOOKS: [Look; 11] = [
    look("sable-glass", InterfaceStyle::Sable, Material::LiquidGlass),
    look(
        "sable-dark-glass",
        InterfaceStyle::Sable,
        Material::DarkLiquidGlass,
    ),
    look(
        "sable-light",
        InterfaceStyle::Sable,
        Material::LightLiquidGlass,
    ),
    look("dither", InterfaceStyle::Dither, Material::PureObsidian),
    look(
        "dither-light",
        InterfaceStyle::Dither,
        Material::LightLiquidGlass,
    ),
    look("focus", InterfaceStyle::Focus, Material::PureObsidian),
    look(
        "focus-light",
        InterfaceStyle::Focus,
        Material::LightLiquidGlass,
    ),
    look("sable-solid", InterfaceStyle::Sable, Material::PureObsidian),
    look("sable-graphite", InterfaceStyle::Sable, Material::Graphite),
    Look {
        theme: Some(NIGHT),
        ..look("night", InterfaceStyle::Sable, Material::LiquidGlass)
    },
    Look {
        theme: Some(DESERT),
        ..look("desert", InterfaceStyle::Dither, Material::PureObsidian)
    },
];
pub(crate) fn skin(l: &Look) -> (Skin, Preferences) {
    let prefs = Preferences {
        interface_style: l.style,
        material: l.material,
        ..Default::default()
    };
    let look = prefs.look(SurfaceId::Search);
    (Skin::of(look, l.theme.is_none(), &prefs, l.theme), prefs)
}
/// Something with light and dark in it, for a glass to lie over. It stands
/// in for the compositor: blurred, and toned as the palette asks.
pub(crate) fn desktop(w: usize, h: usize, p: render::Palette) -> Image {
    let mut pixels = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let hill = ((u * 5.).sin() * 0.14 + 0.55 - v).clamp(-0.2, 0.2) * 2.5 + 0.5;
            let mix = |a: f32, b: f32| (a + (b - a) * hill).clamp(0., 255.) as u32;
            let sun = (1. - ((u - 0.75).powi(2) * 3. + (v - 0.2).powi(2) * 6.).sqrt()).max(0.);
            let add = (sun * 90.) as u32;
            let (r, g, b) = (
                mix(38., 214.) + add,
                mix(44., 150.) + add,
                mix(74., 168.) + add,
            );
            let n = p.seen(r.min(255) << 16 | g.min(255) << 8 | b.min(255));
            pixels.extend([n as u8, (n >> 8) as u8, (n >> 16) as u8, 255])
        }
    }
    Image {
        width: w as u32,
        height: h as u32,
        pixels,
    }
}
pub(crate) fn stage(scale: f32) -> Stage {
    let mut s = Stage::new();
    s.f.scale = scale;
    s.f.row = Row::Middle;
    let mut sizes = vec![s.f.icon_px()];
    let grids = [32, 48, 96, 256].map(|size| s.f.px_of(Shape::Icons(size)));
    sizes.extend(grids);
    sizes.dedup();
    let endings = [
        "",
        "docx",
        "lock",
        "toml",
        "md",
        "jpg",
        "mp4",
        "xlsx",
        "mp3",
        "pdf",
        "zip",
        "ps1",
        "txt",
        "exe",
        "svg",
        "gitattributes",
        "gitignore",
        "lnk",
    ];
    // In the program a worker asks. Here nobody waits.
    let kinds = std::thread::spawn(move || {
        let of = |px: u32| endings.map(|e| (Box::<str>::from(e), kind(e, px)));
        let all = sizes.into_iter().map(|px| (px, of(px).to_vec()));
        all.collect::<Vec<_>>()
    });
    let shared = s.f.shared.clone();
    let mut shared = shared.borrow_mut();
    for (px, kinds) in kinds.join().unwrap() {
        shared.kinds.add(px, kinds)
    }
    let home = |home, name: &str| Pin {
        home,
        path: format!(r"C:\Users\one\{name}").into(),
    };
    shared.pins = vec![
        home(Some(Home::Desktop), "Desktop"),
        home(Some(Home::Downloads), "Downloads"),
        home(Some(Home::Documents), "Documents"),
        home(Some(Home::Pictures), "Pictures"),
        home(None, r"Projects\Sable"),
        home(None, r"Projects\Summer film, first cut"),
    ];
    let drive = |letter: char, label: &str, kind, free: u64, all: u64| Drive {
        root: format!("{letter}:\\").into(),
        letter,
        label: label.into(),
        kind,
        room: (all > 0).then_some((free << 30, all << 30)),
        comes_out: kind == DriveKind::Removable,
    };
    shared.drives = vec![
        drive('C', "System", DriveKind::Fixed, 412, 931),
        drive('E', "Archive", DriveKind::Fixed, 96, 1863),
        drive('F', "Stick", DriveKind::Removable, 21, 58),
        drive('N', "Studio", DriveKind::Network, 0, 0),
    ];
    let used = |path: &str, hours: i64, folder| Used {
        path: format!(r"C:\Users\one\{path}").into(),
        folder,
        time: now_ticks() - hours * HOUR,
    };
    shared.used = vec![
        used(r"Projects\Sable\README.md", 0, false),
        used(r"Projects\Sable\docs", 1, true),
        used(r"Documents\Taxes\Quarterly numbers.xlsx", 3, false),
        used(r"Pictures\Morocco\Desert at dawn.jpg", 26, false),
        used(r"Downloads\setup.exe", 30, false),
        used(r"Projects\Summer film, first cut\Interview.mp4", 49, false),
        used(
            r"Documents\Annual report 2025, final version with comments from everyone.docx",
            24 * 9,
            false,
        ),
        used(r"Music\Theme for strings.mp3", 24 * 33, false),
    ];
    s
}
/// What somebody threw away, by where it was.
fn bin() -> Vec<(&'static str, u64, i64, u32)> {
    let ago = |hours: i64| now_ticks() - hours * HOUR;
    vec![
        (r"C:\Users\one\Downloads\setup.exe", 24_117_248, ago(2), 0),
        (r"C:\Users\one\Projects\Old site", 0, ago(26), DIR),
        (r"C:\Users\one\Desktop\notes.txt", 812, ago(1), 0),
        (
            r"C:\Users\one\Documents\Letters\Zeichnung für Köln (überarbeitet).pdf",
            1_204_331,
            ago(24 * 6),
            0,
        ),
        (
            r"E:\Pictures\2025\Morocco\Desert at dawn.jpg",
            6_912_004,
            ago(24 * 12),
            0,
        ),
        (r"C:\Users\one\Music\Theme.mp3", 8_412_990, ago(24 * 40), 0),
        (r"C:\backup 2025-12-01.zip", 734_003_200, ago(24 * 90), 0),
    ]
}
pub(crate) fn picture(s: &mut Stage, l: &Look, name: &str) {
    let Some(dir) = std::env::var_os("SABLE_REVIEW") else {
        return;
    };
    let (skin, _) = skin(l);
    s.f.lay();
    let (size, scale) = (s.f.size, s.f.scale);
    let r = s.f.renderer.clone();
    r.set_theme(l.theme);
    let behind = skin.body.glass.then(|| {
        let (w, h) = ((size.0 * scale) as usize, (size.1 * scale) as usize);
        desktop(w, h, skin.body)
    });
    let path = Path::new(&dir).join(format!("{}-{name}-{}.png", l.name, (scale * 100.) as u32));
    let image = r.snapshot(size.0, size.1, scale, |c| {
        if let Some(behind) = &behind {
            c.image(behind, 0., 0., size.0, size.1)
        }
        s.f.draw(c, &skin)
    });
    let png = render::encode_png(&image.unwrap()).unwrap();
    std::fs::write(path, png).unwrap()
}
/// The window as it is most of the day.
fn window(l: &Look, scale: f32) {
    let mut s = stage(scale);
    s.show(r"C:\Users\one\Projects\Sable", &project());
    s.f.open_tab(Path::new(r"C:\Users\one\Downloads"), true);
    s.f.wants();
    s.click(s.row(12, false), NONE);
    s.f.now += 1.;
    s.f.step(0.1);
    s.f.lay();
    let at = s.row(8, false);
    s.f.moved((at.0 + 20., at.1), NONE);
    picture(&mut s, l, "window")
}
/// What a person meets on the way, one after another.
fn scenes(l: &Look) {
    let files = project();
    let start = || {
        let mut s = stage(1.);
        s.f.size = (940., 560.);
        s.show(r"C:\Users\one\Projects\Sable", &files);
        s.f.decide(|c| c.hidden = true);
        s.f.lay();
        s
    };
    let shift = Mods {
        shift: true,
        ..CTRL
    };
    // Several chosen, the keyboard on another one, some cut and some hidden.
    let mut s = start();
    s.click(s.row(3, false), NONE);
    s.click(s.row(6, false), SHIFT);
    s.click(s.row(9, false), CTRL);
    s.f.key(Key::Down, CTRL, false);
    s.f.key(Key::Down, CTRL, false);
    let cut = s.f.pane().folder.as_ref().unwrap().rows[13];
    let f = s.f.pane_mut().folder.as_mut().unwrap();
    let list = f.list.clone();
    f.cut.set(&list, cut, true);
    picture(&mut s, l, "chosen");
    // A filter with something to find, and one without.
    let mut s = start();
    s.key(Key::Letter('F'), CTRL);
    s.text("to");
    picture(&mut s, l, "filter");
    s.text("tally different");
    picture(&mut s, l, "nothing");
    // The path being written, and a command.
    let mut s = start();
    s.key(Key::Letter('L'), CTRL);
    s.text("d");
    let Some(Want::Complete { ticket, .. }) = s.f.wants().pop() else {
        panic!("nothing was looked up")
    };
    s.f.completed(ticket, vec!["docs".into(), "drafts".into()]);
    s.key(Key::Down, NONE);
    s.key(Key::Down, NONE);
    picture(&mut s, l, "path");
    s.key(Key::Letter('P'), shift);
    s.text("s");
    picture(&mut s, l, "commands");
    // Two panes, a rectangle being drawn in the second.
    let mut s = start();
    s.f.size = (1180., 560.);
    s.f.lay();
    s.key(Key::Letter('\\'), CTRL);
    s.answer(&files);
    s.f.now += 1.;
    let from = s.row(9, true);
    s.f.down(Button::Left, from, 1, NONE);
    s.f.moved((from.0 + 90., from.1 + 100.), NONE);
    picture(&mut s, l, "panes");
    // A folder that went away, one that takes long, and one that is empty,
    // in a window so small that only icons are left at the side.
    let mut s = start();
    s.f.size = (600., 420.);
    s.f.show(Path::new(r"C:\Users\one\Projects\Old"), vec![]);
    let ticket = s.f.wants().into_iter().find_map(|w| match w {
        Want::Read { ticket, .. } => Some(ticket),
        _ => None,
    });
    s.f.so_far(ticket.unwrap(), 48_200);
    s.f.now += 1.;
    picture(&mut s, l, "slow");
    let gone = Trouble::Gone(r"C:\Users\one\Projects".into());
    s.f.loaded(ticket.unwrap(), Err(gone));
    picture(&mut s, l, "gone")
}
/// Home, This PC and the bin, and a folder that a cloud keeps.
fn places(l: &Look, scale: f32) {
    let mut s = stage(scale);
    s.f.act(Deed::Go(Place::Home));
    s.f.lay();
    s.key(Key::Home, NONE);
    s.key(Key::Right, NONE);
    let at = s.middle(Spot::Cell(0, 6));
    s.f.moved(at, NONE);
    picture(&mut s, l, "home");
    if scale != 1. {
        return;
    }
    s.f.act(Deed::Go(Place::Pc));
    s.f.lay();
    s.f.moved(s.middle(Spot::Out(0, 2)), NONE);
    picture(&mut s, l, "pc");
    // The drive is asked to go, and somebody holds it.
    s.press(Spot::Out(0, 2));
    let held = Ejected::Held(vec!["Paint".into()]);
    s.f.ejected("Stick (F:)", &held);
    s.f.open_tab(&Place::Bin.path(), false);
    s.answer_bin(&bin());
    s.click(s.row(2, false), NONE);
    s.f.ejected("Stick (F:)", &held);
    picture(&mut s, l, "bin");
    // A small window with two panes, one of them at Home, and cloud marks.
    let mut s = stage(1.);
    s.f.size = (900., 560.);
    let mut files = project();
    for (i, f) in files.iter_mut().enumerate() {
        // Online only, here as well, and kept here.
        f.3 |= [0x40_0000, 0x10_0000, 0x8_0000][i % 3]
    }
    s.show(r"C:\Users\one\Cloud", &files);
    s.key(Key::Letter('\\'), CTRL);
    s.answer(&files);
    s.f.act(Deed::Go(Place::Home));
    s.f.lay();
    picture(&mut s, l, "cloud")
}
/// Where an arrow leads, and the columns: one list under the pointer, and
/// one under the keyboard.
fn lists(l: &Look, scale: f32) {
    let files = project();
    let mut s = stage(scale);
    s.f.size = (940., 560.);
    for folder in [
        r"C:\Users\one\Downloads",
        r"C:\Users\one\Projects",
        r"C:\Users\one\Projects\Summer film, first cut\Interviews\Morocco\Second day",
    ] {
        s.show(folder, &files)
    }
    s.f.act(Deed::Go(Place::Bin));
    s.answer_bin(&bin());
    s.show(r"C:\Users\one\Projects\Sable", &files);
    let right = |s: &mut Stage, spot: Spot| {
        let at = s.middle(spot);
        s.f.down(Button::Right, at, 1, NONE);
        s.f.up(Button::Right, at, NONE);
        s.f.lay()
    };
    right(&mut s, Spot::Back);
    s.f.moved(s.middle(Spot::Choice(2)), NONE);
    picture(&mut s, l, "visits");
    // There is no room for the types, and the sizes are not wanted.
    s.key(Key::Escape, NONE);
    s.f.size.0 = 760.;
    s.f.lay();
    s.f.act(Deed::Show(By::Size));
    s.key(Key::F(6), SHIFT);
    s.key(Key::Right, NONE);
    s.key(Key::Down, NONE);
    s.key(Key::Down, NONE);
    picture(&mut s, l, "columns");
    if scale != 1. {
        return;
    }
    // A column on its way to another place, and one that is made wider.
    s.key(Key::Escape, NONE);
    s.f.size.0 = 940.;
    s.f.act(Deed::Show(By::Size));
    s.f.lay();
    let from = s.middle(Spot::Column(0, By::Size));
    s.f.down(Button::Left, from, 1, NONE);
    s.f.moved(s.middle(Spot::Column(0, By::Modified)), NONE);
    picture(&mut s, l, "moving");
    s.f.let_loose();
    let from = s.middle(Spot::Edge(0, By::Modified));
    s.f.down(Button::Left, from, 1, NONE);
    s.f.moved((from.0 - 60., from.1), NONE);
    picture(&mut s, l, "sizing")
}
/// Names as people have them that are hard to set below a picture.
fn hard() -> Vec<(&'static str, u64, i64, u32)> {
    let mut all = project();
    all.extend([
        ("تقرير نهائي عن المشروع الكبير ٢٠٢٦.docx", 4_120, 1, 0),
        ("צילומים מהחופשה בחיפה.jpg", 4_120, 1, 0),
        ("とても長い名前のファイルです、最後まで.png", 4_120, 1, 0),
        ("innocent\u{202e}gpj.exe", 4_120, 1, 0),
        ("Reise 👩‍👩‍👧‍👦 nach Köln.jpg", 4_120, 1, 0),
        (
            "Averyveryverylongnamewithoutanyspaceatall_2026.pdf",
            4_120,
            1,
            0,
        ),
        ("x", 0, 1, DIR),
        ("Budget 2026.xlsx - Shortcut.lnk", 1_240, 1, 0),
    ]);
    // Some in a cloud.
    for (i, f) in all.iter_mut().enumerate().skip(9) {
        f.3 |= [0, 0x40_0000, 0, 0x10_0000, 0, 0x8_0000][i % 6]
    }
    all
}
/// The same folder as a grid, in every size there is a key for.
fn icons(l: &Look, scale: f32) {
    let mut s = stage(scale);
    s.f.size = (1000., 700.);
    s.show(r"C:\Users\one\Projects\Sable", &hard());
    s.f.decide(|c| c.hidden = true);
    let shift = Mods {
        shift: true,
        ..CTRL
    };
    for (key, name) in [
        ('2', "large"),
        ('3', "medium"),
        ('4', "small"),
        ('1', "huge"),
    ] {
        s.f.now += 1.;
        s.key(Key::Letter(key), shift);
        s.f.step(0.1);
        let first = s.f.layout.panes[0].rows.start;
        let row = if key == '1' { first + 1 } else { 10 };
        s.click(s.row(row, false), NONE);
        s.f.now += 1.;
        s.f.step(0.1);
        s.f.lay();
        s.f.moved(s.row(first, false), NONE);
        picture(&mut s, l, &format!("icons-{name}"))
    }
    if scale != 1. {
        return;
    }
    // Several chosen, a rectangle around them, and the list of the button.
    s.key(Key::Letter('2'), shift);
    let from = s.f.layout.panes[0].tiles[1].at;
    let to = s.f.layout.panes[0].tiles[10].at;
    s.f.down(Button::Left, (from.x + 2., from.y + 3.), 1, NONE);
    s.f.moved((to.x + 30., to.y + 60.), NONE);
    picture(&mut s, l, "icons-band");
    s.f.up(Button::Left, (to.x + 30., to.y + 60.), NONE);
    s.key(Key::Right, CTRL);
    s.key(Key::Down, CTRL);
    s.text("");
    s.key(Key::Letter('F'), CTRL);
    s.text("re");
    s.press(Spot::View);
    picture(&mut s, l, "icons-list");
    // Two panes, and a folder with nothing in it.
    s.key(Key::Escape, NONE);
    s.key(Key::Escape, NONE);
    s.key(Key::Letter('\\'), CTRL);
    s.answer(&[]);
    picture(&mut s, l, "icons-empty")
}
/// Something like a photo: a sky, a sun and hills, another for each `seed`.
fn scene(w: u32, h: u32, seed: u32) -> Arc<Image> {
    let of =
        |k: u32| (seed.wrapping_mul(2_654_435_761).rotate_left(k * 7) >> 8 & 255) as f32 / 255.;
    let (sky, low) = ([of(1), of(2), of(3)], [of(2), of(4), of(5) * 0.6 + 0.4]);
    let sun = (of(6), 0.2 + of(7) * 0.4);
    let mut pixels = vec![];
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let hill = |k: f32| 0.62 + 0.1 * k + 0.09 * (u * (5. + k * 3.) + of(8) * 6. + k).sin();
            let far = ((u - sun.0) * w as f32 / h as f32).hypot(v - sun.1);
            let bgr: [f32; 3] = std::array::from_fn(|i| {
                let air = sky[i] * (1. - v) + low[i] * v;
                if v > hill(1.) {
                    0.12 + sky[i] * 0.12
                } else if v > hill(0.) {
                    0.25 + low[i] * 0.2
                } else if far < 0.09 {
                    1.
                } else {
                    air + (0.3 - far).max(0.) * 0.6
                }
            });
            pixels.extend(bgr.map(|c| (c.clamp(0., 1.) * 255.) as u8));
            pixels.push(255)
        }
    }
    Arc::new(Image {
        width: w,
        height: h,
        pixels,
    })
}
/// A ring on nothing, in one grey: a mark as people have them.
fn mark(edge: u32, grey: u8) -> Arc<Image> {
    let middle = edge as f32 / 2.;
    let pixels = (0..edge * edge).flat_map(|i| {
        let (x, y) = ((i % edge) as f32 + 0.5, (i / edge) as f32 + 0.5);
        let far = (x - middle).hypot(y - middle) / middle;
        let on = (1. - ((far - 0.7).abs() - 0.2) * middle).clamp(0., 1.);
        let a = (on * 255.) as u8;
        let c = (grey as f32 * on) as u8;
        [c, c, c, a]
    });
    Arc::new(Image {
        width: edge,
        height: edge,
        pixels: pixels.collect(),
    })
}
/// Folders of photos, with the pictures of all shapes that lie in one.
fn pictures(l: &Look, scale: f32) {
    let mut s = stage(scale);
    s.f.size = (1000., 700.);
    let names: Vec<String> = (0..60)
        .map(|i| format!("IMG_{:04}.jpg", 4180 + i * 7))
        .collect();
    let mut files: Vec<_> = names.iter().map(|n| (n.as_str(), 1, 1, 0)).collect();
    files.extend([
        ("0 a mark, black.png", 1, 1, 0),
        ("0 a mark, white.png", 1, 1, 0),
        ("0 a mark in the middle.png", 1, 1, 0),
        ("0 favicon.png", 1, 1, 0),
        ("0 in the cloud.jpg", 1, 1, 0x40_0000),
        ("0 kept here.jpg", 1, 1, 0x8_0000),
        ("0 a white page.png", 1, 1, 0),
        ("0 damaged.jpg", 1, 1, 0),
        ("0 .hidden.jpg", 1, 1, 2),
        ("0 Holiday", 1, 1, 0x10),
    ]);
    s.show(r"C:\Users\one\Pictures\Morocco", &files);
    s.f.decide(|c| c.hidden = true);
    let shapes = [
        (4, 3),
        (4, 3),
        (3, 4),
        (16, 9),
        (1, 1),
        (4, 3),
        (9, 16),
        (3, 1),
        (3, 2),
    ];
    let give = |s: &mut Stage, late: bool| {
        let all = s.f.pictureless(false);
        for of in all {
            let px = of.px;
            let one = |(entry, path): (u32, PathBuf)| {
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                let (w, h) = shapes[entry as usize % shapes.len()];
                let image = match &*name {
                    "0 a mark, black.png" => Some(mark(px, 10)),
                    "0 a mark, white.png" => Some(mark(px, 250)),
                    "0 a mark in the middle.png" => Some(mark(px, 130)),
                    "0 favicon.png" => Some(mark(16, 130)),
                    "0 damaged.jpg" => None,
                    "0 a white page.png" => crate::shown::tests::plain(px * 5 / 7, px, [255; 4]),
                    _ => Some(scene(px * w / w.max(h), px * h / w.max(h), entry)),
                };
                (entry, image)
            };
            for (entry, image) in of.files.into_iter().map(one) {
                s.f.picture(&(of.list.clone(), entry, px), &image, !late);
            }
        }
    };
    for (shape, name) in [
        (96, "large"),
        (48, "medium"),
        (256, "huge"),
        (128, "between"),
    ] {
        s.f.act(Deed::Look(Shape::Icons(shape)));
        s.f.lay();
        give(&mut s, false);
        let first = s.f.layout.panes[0].rows.start;
        s.click(s.row(first + 2, false), NONE);
        s.f.now += 1.;
        s.f.step(0.1);
        s.f.moved(s.row(first + 1, false), NONE);
        picture(&mut s, l, &format!("pictures-{name}"))
    }
    if scale != 1. {
        return;
    }
    // Some have come, and some are on their way in.
    s.f.act(Deed::Look(Shape::Icons(96)));
    s.f.drop_pictures(false);
    s.f.motion = true;
    s.f.lay();
    give(&mut s, true);
    s.f.now += 0.05;
    picture(&mut s, l, "pictures-coming")
}
macro_rules! looks {
    ($($name:ident: $i:expr),*) => {$(
        #[test]
        #[ignore = "Writes pictures to the folder in SABLE_REVIEW"]
        fn $name() {
            // One kind of picture by name, or all.
            let only = std::env::var("SABLE_REVIEW_ONLY").ok();
            let wanted = |name: &str| only.as_ref().is_none_or(|o| o == name);
            for scale in [1., 1.5, 2.] {
                if wanted("window") {
                    window(&LOOKS[$i], scale)
                }
                if wanted("places") {
                    places(&LOOKS[$i], scale)
                }
                if wanted("lists") {
                    lists(&LOOKS[$i], scale)
                }
                if wanted("icons") {
                    icons(&LOOKS[$i], scale)
                }
                if wanted("pictures") {
                    pictures(&LOOKS[$i], scale)
                }
                if wanted("preview") {
                    preview::previews(&LOOKS[$i], scale)
                }
                if wanted("names") {
                    names::names(&LOOKS[$i], scale)
                }
                if wanted("groups") {
                    groups::groups(&LOOKS[$i], scale)
                }
                if wanted("moving") {
                    moving::moving(&LOOKS[$i], scale)
                }
                if wanted("below") {
                    below::below(&LOOKS[$i], scale)
                }
                if wanted("everyone") {
                    everyone::everyone(&LOOKS[$i], scale)
                }
            }
            if wanted("scenes") {
                scenes(&LOOKS[$i])
            }
        }
    )*};
}
// Each on a thread of its own.
looks! {
    look_sable_glass: 0, look_sable_dark: 1, look_sable_light: 2, look_dither: 3,
    look_dither_light: 4, look_focus: 5, look_focus_light: 6, look_sable_solid: 7,
    look_sable_graphite: 8, look_night: 9, look_desert: 10
}
