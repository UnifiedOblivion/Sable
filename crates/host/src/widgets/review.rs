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
/// `SABLE_KIND=clock` draws one kind alone.
fn chosen() -> Vec<WidgetKind> {
    let only = std::env::var("SABLE_KIND").unwrap_or_default();
    WidgetKind::ALL
        .iter()
        .copied()
        .filter(|k| only.is_empty() || k.label().to_lowercase().starts_with(&only))
        .collect()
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
/// The same with nothing to show.
#[test]
#[ignore]
fn every_empty_face() {
    let (r, _) = headless(16, 16).unwrap();
    for kind in chosen() {
        for style in STYLES {
            let mut set = Set::new(style);
            set.bare();
            let name = format!("{}-{style:?}-empty", slug(kind)).to_lowercase();
            faces(&r, &name, kind, &set, Material::PureObsidian, 1.)
        }
    }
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
            strip(&r, &name, &set, &mut widget, 0.1)
        }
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
