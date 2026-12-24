//! Offline pictures of the capture tools in every style, for a person to
//! look at. Run with `SABLE_REVIEW=<folder> cargo test -p capture --lib --
//! --ignored review_`. No screen is read and no window is shown.
use super::*;
use flight::pose;
use overlay::{still, still_at, Mods, Scene};
use render::{
    encode_png, headless, reading, Canvas, InterfaceStyle, Look, Manner, Material, Palette,
    Preferences, INK, WHITE,
};
use std::sync::Arc;
use std::time::{Duration, Instant};

const SIZE: (i32, i32) = (1180, 720);
const FREE: Mods = Mods {
    shift: false,
    alt: true,
};
const WINDOW: Rect = Rect {
    l: 120,
    t: 90,
    r: 900,
    b: 560,
};
/// Each style, in the materials that change it most.
const LOOKS: [(&str, InterfaceStyle, Material); 6] = [
    ("sable-glass", InterfaceStyle::Sable, Material::LiquidGlass),
    (
        "sable-light",
        InterfaceStyle::Sable,
        Material::LightLiquidGlass,
    ),
    (
        "sable-dark",
        InterfaceStyle::Sable,
        Material::DarkLiquidGlass,
    ),
    (
        "sable-obsidian",
        InterfaceStyle::Sable,
        Material::PitchObsidian,
    ),
    ("dither", InterfaceStyle::Dither, Material::PureObsidian),
    ("focus", InterfaceStyle::Focus, Material::PureObsidian),
];
fn dressed(style: InterfaceStyle, material: Material) -> Dress {
    let prefs = Preferences {
        interface_style: style,
        focus_desktop: true,
        ..Default::default()
    };
    let live = prefs.accent.ramp().live;
    let look = Look {
        material,
        ..Default::default()
    };
    let skin = Palette::untoned(look, &prefs, live).lifted();
    Dress {
        skin: reading(skin),
        how: Manner::new(&skin, &prefs, false),
        hue: if style == InterfaceStyle::Focus {
            WHITE
        } else {
            live
        },
    }
}
fn out() -> std::path::PathBuf {
    let dir = std::path::PathBuf::from(
        std::env::var("SABLE_REVIEW").expect("SABLE_REVIEW names the folder"),
    );
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
fn save(name: &str, image: &Image) {
    let png = encode_png(image).unwrap();
    std::fs::write(out().join(format!("{name}.png")), png).unwrap()
}
fn area() -> Rect {
    Rect {
        l: 0,
        t: 0,
        r: SIZE.0,
        b: SIZE.1,
    }
}
/// A stand-in desktop: a page, a terminal and a dusk behind them.
fn desk(c: &Canvas) {
    let (w, h) = (SIZE.0 as f32, SIZE.1 as f32);
    let sky = [(0., 0x353064, 1.), (0.6, 0x8a6797, 1.), (1., 0x3c3a68, 1.)];
    c.linear(0., 0., w, h, 0., false, &sky);
    c.glow(w * 0.9, h * 0.62, w * 0.4, h * 0.4, 0xe0a08c, 0.8);
    c.fill(120., 90., 780., 470., 0., 0xfafafb, 1.);
    c.fill(120., 90., 780., 40., 0., 0xe7e7ec, 1.);
    c.text("Field notes", 140., 110., 300., 14., 1, 0x1a1a20);
    let lines = [620., 580., 640., 420., 0., 600., 630., 560., 0., 610., 380.];
    for (i, w) in lines.into_iter().enumerate() {
        c.fill(170., 170. + i as f32 * 32., w, 9., 4., 0xb4b4bf, 1.)
    }
    c.fill(930., 140., 210., 300., 0., 0x101014, 1.);
    c.text("cargo test", 950., 170., 180., 13., 2, 0x7ddfa0)
}
fn frame() -> Frame {
    let (r, _) = headless(1, 1).unwrap();
    let pixels = r
        .snapshot(SIZE.0 as f32, SIZE.1 as f32, 1., desk)
        .unwrap()
        .pixels;
    Frame::new(area(), pixels).unwrap()
}
fn scene(look: Dress, intent: Intent) -> Scene {
    let screen = Monitor {
        rect: area(),
        work: area(),
        scale: 1.,
        hmon: 0,
    };
    let window = Win {
        rect: WINDOW,
        title: "Field notes".into(),
    };
    let mut s = Scene::new(vec![screen], vec![window], intent, 420, 300);
    s.look = look;
    s
}
/// What a frame of the overlay costs on the CPU target a still is drawn to:
/// the first, which makes what the rest keep, and one of the rest.
#[test]
#[ignore]
fn bench_overlay() {
    let frame = frame();
    let least = |all: &[f64]| all.iter().copied().fold(f64::MAX, f64::min);
    let time = |name: String, s: &Scene| {
        let runs: Vec<_> = (0..12).map(|_| overlay::timed(s, &frame, 12)).collect();
        let first: Vec<f64> = runs.iter().map(|r| r[0]).collect();
        let rest: Vec<f64> = runs.iter().flat_map(|r| r[1..].to_vec()).collect();
        println!(
            "FRAME {name} first {:.3} then {:.3}",
            least(&first),
            least(&rest)
        )
    };
    for i in [0, 4, 5] {
        let (look, style, material) = LOOKS[i];
        let mut s = scene(dressed(style, material), Intent::Capture);
        s.reduce = true;
        time(format!("aim {look}"), &s);
        s.down(240, 160);
        s.moved(744, 418, FREE);
        time(format!("draw {look}"), &s);
        s.up(744, 418);
        let (x, y) = s.bar().unwrap().buttons[2].1.center();
        s.moved(x, y, FREE);
        time(format!("chosen {look}"), &s);
    }
}
/// The overlay at every step.
#[test]
#[ignore]
fn review_overlay() {
    let frame = frame();
    let picture = |name: &str, s: &Scene| save(name, &still(s, &frame).unwrap());
    for (look, style, material) in LOOKS {
        let mut s = scene(dressed(style, material), Intent::Capture);
        s.reduce = true;
        picture(&format!("capture-aim-{look}"), &s);
        s.down(240, 160);
        s.moved(744, 418, FREE);
        picture(&format!("capture-draw-{look}"), &s);
        s.up(744, 418);
        picture(&format!("capture-rest-{look}"), &s);
        let (x, y) = s.bar().unwrap().buttons[2].1.center();
        s.moved(x, y, FREE);
        picture(&format!("capture-chosen-{look}"), &s);
        s.down(744, 300);
        s.moved(790, 300, FREE);
        picture(&format!("capture-held-{look}"), &s);
        let mut s = scene(dressed(style, material), Intent::Circle { cloud: true });
        s.reduce = true;
        for i in 0..=150 {
            let a = i as f32 * std::f32::consts::TAU / 150.;
            let at = (
                500 + (300. * a.cos()) as i32,
                300 + ((120. + 4. * (3. * a).cos()) * a.sin()) as i32,
            );
            s.moved(at.0, at.1, FREE);
            if i == 94 {
                save(&format!("circle-draw-{look}"), &still(&s, &frame).unwrap())
            }
        }
        save(&format!("circle-done-{look}"), &still(&s, &frame).unwrap());
    }
}
/// `count` frames of a part of the overlay, `every` apart, one under another.
fn film(
    name: &str,
    s: &Scene,
    from: Instant,
    (count, every): (u32, f32),
    part: Rect,
    frame: &Frame,
) {
    let (w, h) = (part.w() as usize, part.h() as usize);
    let mut all = Image {
        width: w as u32,
        height: (h as u32 + 4) * count,
        pixels: vec![],
    };
    for i in 0..count {
        let now = from + Duration::from_secs_f32(every * i as f32 / 1000.);
        let shot = still_at(s, frame, Some(now)).unwrap();
        for y in part.t as usize..part.b as usize {
            let at = (y * shot.width as usize + part.l as usize) * 4;
            all.pixels.extend(&shot.pixels[at..at + w * 4])
        }
        all.pixels.extend(vec![0; w * 4 * 4]);
    }
    save(name, &all)
}
#[test]
#[ignore]
fn review_overlay_motion() {
    let frame = frame();
    for i in [0, 4, 5] {
        let (look, style, material) = LOOKS[i];
        let mut s = scene(dressed(style, material), Intent::Capture);
        s.down(240, 160);
        s.moved(744, 418, FREE);
        s.up(744, 418);
        let from = Instant::now();
        let bar = s.bar().unwrap().rect;
        let part = Rect {
            l: (bar.l - 24).max(0),
            t: bar.t - 26,
            r: bar.r + 24,
            b: bar.b + 24,
        };
        let name = |step: &str| format!("film-capture-{step}-{look}");
        film(&name("rise"), &s, from, (8, 26.), part, &frame);
        let (x, y) = s.bar().unwrap().buttons[5].1.center();
        s.moved(x, y, FREE);
        let from = Instant::now();
        film(&name("plate"), &s, from, (10, 34.), part, &frame);
    }
}
/// The recording frame, open and closed, and a pin at rest and lifted, on
/// the same desktop.
#[test]
#[ignore]
fn review_rim_and_pin() {
    let (r, _) = headless(1, 1).unwrap();
    let desk = Arc::new(Image {
        width: SIZE.0 as u32,
        height: SIZE.1 as u32,
        pixels: frame().pixels,
    });
    let taken = Rect {
        l: 200,
        t: 150,
        r: 460,
        b: 330,
    };
    let shot = frame().crop(taken).unwrap();
    for (look, style, material) in LOOKS {
        wear(dressed(style, material));
        let place = |r: &Rect| (r.l as f32, r.t as f32, r.w() as f32, r.h() as f32);
        let region = |l: i32| Rect {
            l,
            t: 120,
            r: l + 300,
            b: 330,
        };
        let rims = [(region(150), false), (region(740), true)]
            .map(|(area, live)| rim::still(&r, area, self::area(), 1., live).unwrap());
        let pins = [0., 1.].map(|lift| Arc::new(pin::card_lifted(&shot, 1., lift).unwrap()));
        let image = r
            .snapshot(SIZE.0 as f32, SIZE.1 as f32, 1., |c| {
                c.image_arc(&desk, 0., 0., SIZE.0 as f32, SIZE.1 as f32);
                for (at, image) in &rims {
                    let (x, y, w, h) = place(at);
                    c.image(image, x, y, w, h)
                }
                for (i, pin) in pins.iter().enumerate() {
                    let x = 180. + i as f32 * 480.;
                    c.image_arc(pin, x, 420., pin.width as f32, pin.height as f32)
                }
            })
            .unwrap();
        save(&format!("rim-pin-{look}"), &image)
    }
    gfx::unwear()
}
/// A picture on its way to the Notch: eight moments of it at once.
#[test]
#[ignore]
fn review_flight() {
    let (r, _) = headless(1, 1).unwrap();
    let whole = frame();
    let from = Rect {
        l: 240,
        t: 260,
        r: 744,
        b: 640,
    };
    let to = Rect {
        l: 490,
        t: 0,
        r: 690,
        b: 36,
    };
    let shot = Arc::new(whole.crop(from).unwrap());
    let desk = Arc::new(Image {
        width: SIZE.0 as u32,
        height: SIZE.1 as u32,
        pixels: whole.pixels,
    });
    let image = r
        .snapshot(SIZE.0 as f32, SIZE.1 as f32, 1., |c| {
            c.image_arc(&desk, 0., 0., SIZE.0 as f32, SIZE.1 as f32);
            c.fill(490., -12., 200., 48., 14., 0, 1.);
            for i in 0..8 {
                let p = pose(from, to, i as f32 / 7.);
                let (w, h) = (from.w() as f32 * p.k, from.h() as f32 * p.k);
                c.fade(p.alpha * 0.8, || {
                    c.rounded_image_arc(&shot, p.x, p.y, w, h, 8. * p.k, false);
                    c.ring(p.x, p.y, w, h, 8. * p.k, INK, 0.6, 1.)
                })
            }
        })
        .unwrap();
    save("flight", &image)
}
