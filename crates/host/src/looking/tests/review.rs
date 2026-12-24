//! Pictures of the card over a folder, for a person to look at: every style,
//! light, dark and a contrast theme, at the scales people have. Run with
//! `SABLE_REVIEW=<folder> cargo test -p sable --bin sable -- --ignored
//! review_folders`. The files in them are made for this and gone after it.
use super::*;
use crate::window_preview::{draw_folder_base, draw_folder_over, thick, Pose};
use platform_win::contrast::ContrastTheme;
use std::{fs, os::windows::fs::*, time::SystemTime};

struct Dress {
    name: &'static str,
    style: InterfaceStyle,
    material: Material,
    theme: Option<ContrastTheme>,
}
const fn dress(name: &'static str, style: InterfaceStyle, material: Material) -> Dress {
    Dress {
        name,
        style,
        material,
        theme: None,
    }
}
const DRESSES: [Dress; 9] = {
    use InterfaceStyle::*;
    use Material::*;
    [
        dress("sable-glass", Sable, LiquidGlass),
        dress("sable-dark", Sable, DarkLiquidGlass),
        dress("sable-light", Sable, LightLiquidGlass),
        dress("dither", Dither, PureObsidian),
        dress("dither-light", Dither, LightLiquidGlass),
        dress("focus", Focus, Graphite),
        dress("focus-light", Focus, LightLiquidGlass),
        Dress {
            theme: Some(ContrastTheme {
                window: 0x000000,
                text: 0xffffff,
                highlight: 0xd6b4fd,
                chosen: 0x2b2b2b,
            }),
            ..dress("night", Sable, LiquidGlass)
        },
        Dress {
            theme: Some(ContrastTheme {
                window: 0xfffaef,
                text: 0x3d3d3d,
                highlight: 0x903909,
                chosen: 0xfff5e3,
            }),
            ..dress("desert", Dither, PureObsidian)
        },
    ]
};
/// Around each card on a sheet.
const ROUND: f32 = 26.;

/// Half of it dark and half bright, as a desktop may be.
fn desktop(c: &Canvas, (w, h): (f32, f32)) {
    let steps = [
        (0., 0x10131f, 1.),
        (0.45, 0x35508e, 1.),
        (0.7, 0xe6cfae, 1.),
        (1., 0xf4f1ea, 1.),
    ];
    c.linear(0., 0., w, h, 0., true, &steps)
}
/// Some hills in the evening.
fn photo() -> Vec<u8> {
    let (r, _) = headless(8, 8).unwrap();
    let hills = r.snapshot(900., 600., 1., |c| {
        let sky = [(0., 0x274a7a, 1.), (0.6, 0xe8a978, 1.), (1., 0xf5d7a8, 1.)];
        c.linear(0., 0., 900., 600., 0., true, &sky);
        c.fill(600., 210., 92., 92., 46., 0xfff1d6, 1.);
        for (i, ink) in [0x7c5a5a, 0x4d3f4f, 0x24283a].into_iter().enumerate() {
            let i = i as f32;
            for x in 0..90 {
                let u = x as f32 / 90. * (5. + i * 2.) + i * 1.7;
                let y = 330. + i * 80. + u.sin() * 38.;
                c.fill(x as f32 * 10., y, 11., 600. - y, 0., ink, 1.)
            }
        }
    });
    render::encode_png(&hills.unwrap()).unwrap()
}
fn dated(path: &Path, hours: u64) {
    let time = SystemTime::now() - Duration::from_secs(hours * 3600);
    // A folder is opened with this mark alone.
    let mut how = fs::OpenOptions::new();
    let file = how.write(true).custom_flags(0x0200_0000).open(path);
    let times = fs::FileTimes::new().set_modified(time).set_created(time);
    file.unwrap().set_times(times).unwrap()
}
/// A folder as people have them, with one more file than there is room for.
fn downloads(dir: &Path) {
    let text = "Trip to Morocco\n\nDay 1. We landed in Marrakesh after dark. The air smelled of dust and oranges, and the driver knew every short cut but the last one.\n\nDay 2. Breakfast on the roof, 24 °C, no wind.\n";
    for (hours, name, bytes) in [
        (0, "Desert at dawn.png", photo()),
        (2, "Trip to Morocco.txt", text.as_bytes().to_vec()),
        (
            27,
            "Annual report 2025, final version with comments from everyone.docx",
            vec![0; 2_483_112],
        ),
        (30, "invoice\u{202e}fdp.exe", vec![0; 24_117]),
        (49, "تقرير المبيعات للربع الأخير.xlsx", vec![0; 318_422]),
        (24 * 40, "backup 2026-11-14.zip", vec![0; 1_734_003]),
        (24 * 400, "old.mp3", vec![0; 8_412]),
    ] {
        let path = dir.join(name);
        fs::write(&path, bytes).unwrap();
        dated(&path, hours)
    }
    for name in ["Holiday", "Taxes"] {
        fs::create_dir(dir.join(name)).unwrap();
        dated(&dir.join(name), 9000)
    }
}
/// The card as it is now, with nothing behind it.
fn still(r: &Room, grown: f32, ink: f32) -> Image {
    let (card, _, scale) = r.app.previews.glance().unwrap();
    let (w, h) = card.size();
    let skin = thick(r.app.palettes[MENU]);
    let pose = Pose {
        grown,
        ink,
        ..Pose::of((w, h), ROUND, ROUND, w * 0.42)
    };
    let draw = |c: &Canvas| {
        draw_folder_base(c, card, skin, pose);
        draw_folder_over(c, card, skin, pose);
        if let Some(at) = card.over.filter(|_| card.keyed).and_then(|o| card.place(o)) {
            let ring = |r: ::files::Rect| crate::access::Ring {
                x: r.x + ROUND,
                y: r.y + ROUND,
                w: r.w,
                h: r.h,
            };
            let within = ring(::files::Rect::new(0., 0., w, h));
            crate::access::draw_ring(c, skin, skin.widget_accent, ring(at), Some(within))
        }
    };
    let (w, h) = (w + 2. * ROUND, h + 2. * ROUND);
    r.app.renderer.snapshot(w, h, scale, draw).unwrap()
}
/// Stills side by side on one desktop, in columns of these.
fn sheet(r: &Room, scale: f32, columns: &[&[&Image]]) -> Image {
    let units = |px: u32| px as f32 / scale;
    let wide = |all: &[&Image]| all.iter().map(|i| units(i.width)).fold(0., f32::max);
    let high = |all: &[&Image]| all.iter().map(|i| units(i.height)).sum::<f32>();
    let w = columns.iter().map(|c| wide(c)).sum::<f32>();
    let h = columns.iter().map(|c| high(c)).fold(0., f32::max);
    let draw = |c: &Canvas| {
        desktop(c, (w, h));
        let mut x = 0.;
        for column in columns {
            let mut y = 0.;
            for image in *column {
                let (w, h) = (units(image.width), units(image.height));
                c.image(image, x, y, w, h);
                y += h
            }
            x += wide(column)
        }
    };
    r.app.renderer.set_theme(None);
    r.app.renderer.snapshot(w, h, scale, draw).unwrap()
}
fn save(dir: &Path, name: &str, image: &Image) {
    let png = render::encode_png(image).unwrap();
    fs::write(dir.join(name), png).unwrap()
}
fn put_on(r: &mut Room, d: &Dress) {
    let prefs = &mut r.app.bar.prefs;
    prefs.interface_style = d.style;
    prefs.material = d.material;
    r.app.theme = d.theme;
    r.app.layout().unwrap();
    r.pass()
}
fn over(r: &mut Room, spot: Option<Spot>, keyed: bool) {
    r.app.previews.change(|g| (g.over, g.keyed) = (spot, keyed));
    r.pass()
}
/// Where the pictures go, if anybody wants them.
fn pictures() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var_os("SABLE_REVIEW")?);
    fs::create_dir_all(&dir).unwrap();
    Some(dir)
}
/// One sheet for every dress, at one scale.
fn sheets(scale: f32) {
    let Some(dir) = pictures() else { return };
    on_stage(|| {
        let mut r = Room::at(&["Downloads", "Empty", "Silent"], scale);
        downloads(&r.dirs[0].0);
        let quiet = r.dirs[2].0.clone();
        for d in &DRESSES {
            silence(&quiet, true);
            r.rest(0);
            r.until("read", |r| r.is_there());
            r.until("done", |r| r.at_work().0 == 0);
            r.pass();
            put_on(&mut r, d);
            over(&mut r, Some(Spot::File(1)), false);
            let list = still(&r, 1., 1.);
            over(&mut r, Some(Spot::File(0)), true);
            let keyed = still(&r, 1., 1.);
            let mut look = |i: usize, spot| {
                r.app.card_press(Spot::Eye(i)).unwrap();
                r.until("seen", |r| {
                    r.pass();
                    r.app.looking.looks.is_some() && r.card().is_whole()
                });
                r.some(150);
                over(&mut r, spot, false);
                let still = still(&r, 1., 1.);
                r.app.card_press(Spot::Back).unwrap();
                still
            };
            let photo = look(0, None);
            let text = look(1, Some(Spot::Back));
            r.leave();
            let mut said = |folder: usize, spot| {
                r.rest(folder);
                r.until("shown", |r| r.app.previews.glance().is_some());
                put_on(&mut r, d);
                over(&mut r, spot, false);
                let still = still(&r, 1., 1.);
                r.leave();
                still
            };
            let empty = said(1, None);
            let silent = said(2, Some(Spot::Whole));
            silence(&quiet, false);
            r.until("over", |r| r.at_work() == (0, false));
            let sheet = sheet(
                &r,
                scale,
                &[&[&list, &empty, &silent], &[&keyed], &[&photo, &text]],
            );
            let name = format!("dock-folder-{}-{}.png", d.name, (scale * 100.) as u32);
            save(&dir, &name, &sheet)
        }
    })
}
#[test]
#[ignore = "writes pictures to SABLE_REVIEW"]
fn review_folders_100() {
    sheets(1.)
}
#[test]
#[ignore = "writes pictures to SABLE_REVIEW"]
fn review_folders_150() {
    sheets(1.5)
}
#[test]
#[ignore = "writes pictures to SABLE_REVIEW"]
fn review_folders_200() {
    sheets(2.)
}
/// What Search found, looked at in the place of the results: a text with the
/// pane open, a photo without it, and a folder.
fn found_sheets(scale: f32) {
    use super::found::{choose, open, press, until};
    let Some(dir) = pictures() else { return };
    on_stage(|| {
        let mut r = Room::at(&["Downloads"], scale);
        downloads(&r.dirs[0].0);
        let files: [(&str, &[u8]); 2] = [("Trip to Morocco.txt", b""), ("Desert at dawn.png", b"")];
        open(&mut r, &files, "downloads");
        for d in &DRESSES {
            put_on(&mut r, d);
            let mut look = |name, pane| {
                r.app.bar.preview = pane;
                choose(&mut r, name);
                press(&mut r, VK_SPACE);
                until(&mut r, "seen", |r| r.app.bar.look_stands());
                r.some(150);
                r.app.paint_search(1.).unwrap();
                let skin = r.app.palettes[SEARCH];
                let shot = crate::launcher::review::shoot(&r.app.bar, skin, scale);
                press(&mut r, VK_SPACE);
                until(&mut r, "away", |r| !r.app.bar.look_stands());
                shot
            };
            let text = look("Trip to Morocco.txt", true);
            let photo = look("Desert at dawn.png", false);
            let folder = look("Downloads", false);
            let sheet = sheet(&r, scale, &[&[&text], &[&photo, &folder]]);
            let name = format!("search-look-{}-{}.png", d.name, (scale * 100.) as u32);
            save(&dir, &name, &sheet)
        }
    })
}
#[test]
#[ignore = "writes pictures to SABLE_REVIEW"]
fn review_found_100() {
    found_sheets(1.)
}
#[test]
#[ignore = "writes pictures to SABLE_REVIEW"]
fn review_found_150() {
    found_sheets(1.5)
}
#[test]
#[ignore = "writes pictures to SABLE_REVIEW"]
fn review_found_200() {
    found_sheets(2.)
}
/// How it comes out of its icon.
#[test]
#[ignore = "writes pictures to SABLE_REVIEW"]
fn review_folders_growing() {
    let Some(dir) = pictures() else { return };
    on_stage(|| {
        let mut r = Room::at(&["Downloads"], 1.);
        downloads(&r.dirs[0].0);
        r.rest(0);
        r.until("read", |r| r.is_there());
        r.until("done", |r| r.at_work().0 == 0);
        r.pass();
        put_on(&mut r, &DRESSES[1]);
        let grows = [0., 0.35, 0.7, 1.].map(|grown| still(&r, grown, 1.));
        let columns = grows.each_ref().map(|i| [i]);
        let columns = columns.each_ref().map(|c| &c[..]);
        save(&dir, "dock-folder-grows.png", &sheet(&r, 1., &columns))
    })
}
