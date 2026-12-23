//! Offline pictures of the widgets: every kind in every face and size, over
//! the kind of desktop each material has behind it, and the faces that move
//! as strips. Ignored tests, so a normal run draws nothing.
//!
//! `SABLE_CARDS_OUT=<dir> cargo test -p sable --bin sable widgets::review -- --ignored`
use super::focus::Stage;
use super::tests::{Set, STYLES};
use super::*;
use crate::cards_review::{dress, ground, save};

const SIZES: [WidgetSize; 3] = [WidgetSize::Small, WidgetSize::Medium, WidgetSize::Large];
/// Space around each widget on a sheet.
const EDGE: f32 = 14.;

fn stand(c: &Canvas, widget: &Widget, skin: Palette, hue: u32) {
    crate::cards::sheet(c, widget.at.w, widget.at.h, widget.at.r, skin, 12.);
    widget.draw(c, skin, hue)
}
/// Every face of a kind, small, medium and large side by side.
fn faces(r: &Renderer, name: &str, kind: WidgetKind, set: &Set, material: Material, scale: f32) {
    let old = menu::SKIN.get();
    let (skin, hue) = dress(&set.prefs, material);
    let skin = skin.reading_surface();
    let rows = kind.faces().len();
    let page = (
        SIDE + 2. * LONG + 4. * EDGE,
        (LONG + EDGE) * rows as f32 + EDGE,
    );
    let image = r
        .snapshot(page.0, page.1, scale, |c| {
            ground(c, skin, page);
            for face in 0..rows {
                let mut x = EDGE;
                for size in SIZES {
                    let widget = Widget::new(kind, size, Some(face as u8), &set.sources());
                    c.local(x, EDGE + (LONG + EDGE) * face as f32, 1., || {
                        stand(c, &widget, skin, hue)
                    });
                    x += widget.at.w + EDGE
                }
            }
        })
        .unwrap();
    save(&format!("{name}.png"), &image);
    menu::SKIN.set(old)
}
const LOOKS: [(&str, Material); 4] = [
    ("pitch", Material::PitchObsidian),
    ("dark", Material::DarkLiquidGlass),
    ("glass", Material::LiquidGlass),
    ("light", Material::LightLiquidGlass),
];
/// `SABLE_KIND=clock,notes` draws those kinds alone.
fn chosen() -> Vec<WidgetKind> {
    let only = std::env::var("SABLE_KIND").unwrap_or_default();
    let asked = |k: &WidgetKind| only.split(',').any(|name| slug(*k).starts_with(name));
    WidgetKind::ALL.iter().copied().filter(asked).collect()
}
fn slug(kind: WidgetKind) -> String {
    kind.label().to_lowercase().replace(' ', "-")
}
#[test]
#[ignore]
fn every_face() {
    let (r, _) = headless(16, 16).unwrap();
    for kind in chosen() {
        for style in STYLES {
            for (look, material) in LOOKS {
                let set = Set::new(style);
                let name = format!("{}-{style:?}-{look}", slug(kind)).to_lowercase();
                faces(&r, &name, kind, &set, material, 1.)
            }
        }
    }
}
/// Every kind with nothing to show, small and medium, two kinds to a row.
fn empty(r: &Renderer, style: InterfaceStyle, material: Material, name: &str) {
    let old = menu::SKIN.get();
    let mut set = Set::new(style);
    set.bare();
    let (skin, hue) = dress(&set.prefs, material);
    let skin = skin.reading_surface();
    let pair = SIDE + LONG + 2. * EDGE;
    let page = (pair * 2. + EDGE, (SIDE + EDGE) * 5. + EDGE);
    let image = r
        .snapshot(page.0, page.1, 1., |c| {
            ground(c, skin, page);
            for (i, kind) in WidgetKind::ALL.iter().enumerate() {
                let (x, y) = ((i % 2) as f32 * pair, (i / 2) as f32 * (SIDE + EDGE));
                for (x, size) in [
                    (x + EDGE, WidgetSize::Small),
                    (x + 2. * EDGE + SIDE, WidgetSize::Medium),
                ] {
                    let widget = Widget::new(*kind, size, Some(0), &set.sources());
                    c.local(x, y + EDGE, 1., || stand(c, &widget, skin, hue))
                }
            }
        })
        .unwrap();
    save(&format!("empty-{name}.png").to_lowercase(), &image);
    menu::SKIN.set(old)
}
#[test]
#[ignore]
fn every_empty_kind() {
    let (r, _) = headless(16, 16).unwrap();
    for style in STYLES {
        for (look, material) in [LOOKS[0], LOOKS[3]] {
            empty(&r, style, material, &format!("{style:?}-{look}"))
        }
    }
}
/// Every kind and size for `crate::pixels`, in a window of its own as the
/// desktop has it, and the lights of those that move.
pub fn pixels(
    r: &Renderer,
    (style, material, scale): (InterfaceStyle, Material, f32),
    book: &mut crate::pixels::Book,
) {
    use super::desk::{draw_sheet, PAD};
    let old = menu::SKIN.get();
    let set = Set::new(style);
    r.set_tools(&set.prefs);
    let (skin, hue) = dress(&set.prefs, material);
    let skin = skin.reading_surface();
    for &kind in WidgetKind::ALL {
        for size in SIZES {
            let mut widget = Widget::new(kind, size, None, &set.sources());
            let side = |v: f32| ((v + 2. * PAD) * scale).round() as i32;
            let bounds = RECT {
                left: 0,
                top: 0,
                right: side(widget.at.w),
                bottom: side(widget.at.h),
            };
            let name = format!("widget-{}-{size:?}", slug(kind)).to_lowercase();
            let mut cache = None;
            let draw = |widget: &Widget, cache: &mut Option<Cache>| {
                r.frame(cache, bounds, scale, |c| {
                    c.local(PAD, PAD, 1., || {
                        draw_sheet(c, widget, skin);
                        widget.draw_base(c, skin, hue);
                        widget.draw_live(c, skin, hue)
                    })
                })
                .unwrap()
            };
            draw(&widget, &mut cache);
            book.still(&name, bounds, &cache);
            // Under the pointer its lights run.
            widget.point(Some((2., 2.)));
            for n in 0..if book.films { 4 } else { 1 } {
                widget.update(1. / 15., Motion::Full, skin);
                if widget.lit() {
                    widget.light(1. / 15.)
                }
                draw(&widget, &mut cache);
                book.frame(&name, n, bounds, &cache)
            }
        }
    }
    menu::SKIN.set(old)
}
/// The tiles of the Hub, in every style.
#[test]
#[ignore]
fn tiles() {
    let (r, _) = headless(16, 16).unwrap();
    let old = menu::SKIN.get();
    let page = (TILE.0 * 5. + 60., (TILE.1 + 10.) * 2. + 10.);
    let image = r
        .snapshot(page.0, page.1 * 3., 1., |c| {
            for (row, style) in STYLES.into_iter().enumerate() {
                let set = Set::new(style);
                let (skin, hue) = dress(&set.prefs, Material::PureObsidian);
                c.local(0., page.1 * row as f32, 1., || {
                    ground(c, skin, page);
                    for (i, kind) in WidgetKind::ALL.iter().enumerate() {
                        let widget = Widget::new(*kind, WidgetSize::Medium, None, &set.sources());
                        let (x, y) = ((i % 5) as f32, (i / 5) as f32);
                        c.local(
                            10. + (TILE.0 + 10.) * x,
                            10. + (TILE.1 + 10.) * y,
                            1.,
                            || {
                                c.panel(0., 0., TILE.0, TILE.1, 16., skin);
                                draw_tile(c, widget.glance(), *kind, TILE, None, skin, hue)
                            },
                        )
                    }
                })
            }
        })
        .unwrap();
    save("tiles.png", &image);
    menu::SKIN.set(old)
}
/// Twelve moments of one widget, `every` seconds apart.
fn strip(r: &Renderer, name: &str, set: &Set, widget: &mut Widget, every: f32) {
    let old = menu::SKIN.get();
    let (skin, hue) = dress(&set.prefs, Material::PureObsidian);
    let skin = skin.reading_surface();
    let (w, h) = (widget.at.w + EDGE, widget.at.h + EDGE);
    let across = if w > 300. { 4 } else { 6 };
    let page = (w * across as f32 + EDGE, h * (12 / across) as f32 + EDGE);
    let image = r
        .snapshot(page.0, page.1, 1., |c| {
            ground(c, skin, page);
            for step in 0..12 {
                let (x, y) = ((step % across) as f32, (step / across) as f32);
                c.local(EDGE + w * x, EDGE + h * y, 1., || {
                    stand(c, widget, skin, hue)
                });
                // As the shell does it: many small steps to a picture.
                for _ in 0..4 {
                    widget.update(every / 4., Motion::Full, skin);
                    if widget.lit() {
                        widget.light(every / 4.)
                    }
                }
            }
        })
        .unwrap();
    save(&format!("strip-{name}.png"), &image);
    menu::SKIN.set(old)
}
/// What one frame of each face costs while it moves, at 100%, on the
/// processor: `-- --ignored --nocapture`.
#[test]
#[ignore]
fn a_frame_in_motion() {
    use {WidgetKind::*, WidgetSize::*};
    let (r, bounds) = headless(LONG as i32 + 28, SIDE as i32 + 28).unwrap();
    let old = menu::SKIN.get();
    for style in STYLES {
        let set = Set::new(style);
        let (skin, hue) = dress(&set.prefs, Material::LiquidGlass);
        let mut cache = None;
        for (kind, size, face) in [
            (Weather, Medium, 0),
            (Timer, Medium, 0),
            (Timer, Medium, 1),
            (Media, Medium, 2),
            (System, Medium, 0),
            (System, Medium, 2),
            (Storage, Medium, 1),
            (Clock, Medium, 2),
            (Agents, Medium, 0),
        ] {
            let mut widget = Widget::new(kind, size, Some(face), &set.sources());
            let mut times: Vec<_> = (0..60)
                .map(|_| {
                    widget.point(Some((2., 2.)));
                    widget.update(1. / 60., Motion::Full, skin);
                    widget.light(1. / 60.);
                    let t = std::time::Instant::now();
                    r.frame(&mut cache, bounds, 1., |c| {
                        c.local(EDGE, EDGE, 1., || stand(c, &widget, skin, hue))
                    })
                    .unwrap();
                    t.elapsed().as_secs_f64() * 1000.
                })
                .collect();
            times.sort_by(f64::total_cmp);
            let name = kind.faces()[usize::from(face)];
            println!("{style:?} {kind:?} {name}: {:.2} ms", times[30])
        }
    }
    menu::SKIN.set(old)
}
#[test]
#[ignore]
fn in_motion() {
    let (r, _) = headless(16, 16).unwrap();
    for style in STYLES {
        let tag = format!("{style:?}").to_lowercase();
        // A focus session that ends, in each of its faces.
        for (face, name) in WidgetKind::Timer.faces().iter().enumerate() {
            let mut set = Set::new(style);
            let mut widget = Widget::new(
                WidgetKind::Timer,
                WidgetSize::Small,
                Some(face as u8),
                &set.sources(),
            );
            set.stage(Stage::Done);
            widget.feed(&set.sources());
            let name = format!("finish-{}-{tag}", name.to_lowercase());
            strip(&r, &name, &set, &mut widget, 0.06)
        }
        // How it stands once it has, in the two larger sizes.
        let mut set = Set::new(style);
        set.stage(Stage::Done);
        faces(
            &r,
            &format!("done-{tag}"),
            WidgetKind::Timer,
            &set,
            LOOKS[0].1,
            1.,
        );
        // The minute turns.
        for (face, name) in WidgetKind::Clock.faces().iter().enumerate() {
            let mut set = Set::new(style);
            let mut widget = Widget::new(
                WidgetKind::Clock,
                WidgetSize::Small,
                Some(face as u8),
                &set.sources(),
            );
            set.now.wMinute += 1;
            set.ms += 60_000;
            widget.feed(&set.sources());
            let name = format!("minute-{}-{tag}", name.to_lowercase());
            strip(&r, &name, &set, &mut widget, 0.06)
        }
        // The lights under a pointer.
        for (kind, face, size) in [
            (WidgetKind::Weather, 0, WidgetSize::Medium),
            (WidgetKind::Storage, 1, WidgetSize::Small),
            (WidgetKind::Media, 1, WidgetSize::Medium),
            (WidgetKind::Media, 2, WidgetSize::Small),
            (WidgetKind::System, 0, WidgetSize::Small),
        ] {
            let set = Set::new(style);
            let mut widget = Widget::new(kind, size, Some(face), &set.sources());
            widget.point(Some((2., 2.)));
            let name = format!("{}-{face}-{tag}", slug(kind));
            strip(&r, &name, &set, &mut widget, 0.12)
        }
        // From one face to another.
        let set = Set::new(style);
        let mut widget = Widget::new(
            WidgetKind::Clock,
            WidgetSize::Small,
            Some(0),
            &set.sources(),
        );
        widget.wear(WidgetSize::Small, Some(1), &set.sources());
        strip(&r, &format!("face-{tag}"), &set, &mut widget, 0.04)
    }
}
