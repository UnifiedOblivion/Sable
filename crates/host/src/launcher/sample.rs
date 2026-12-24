//! The picture of Search in Settings. The first apps and the quick controls
//! are the user's. What is looked for, what is found and what is on the Shelf
//! are made up.
use super::*;
use crate::notch::sample::{picture_at, Reel, Still, PACE};
use crate::widgets::sample::Set;
use artifacts::Kind as Made;
use platform_win::preferences::ControlId;
use platform_win::settings::EthernetInfo;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What is typed for results, for the app among them, and for an answer.
const QUERY: &str = "display";
const NARROWED: &str = "display t";
const ASKED: &str = "12 km to mi";
/// The app that is found, which no user has.
const FOUND: (&str, u32, Glyph) = ("Display Tuner", 0x2aa7b8, Glyph::Display);
/// What stands beside the user's own apps where there are only a few.
const APPS: [(&str, u32, Glyph); 5] = [
    ("Calendar", 0xe05a4e, Glyph::Clock),
    ("Photos", 0x3f8be0, Glyph::Image),
    ("Notepad", 0xe0a13a, Glyph::Memo),
    ("Calculator", 0x5b6472, Glyph::Grid),
    ("Camera", 0x7a5fd0, Glyph::Camera),
];
const FILES: [(&str, u64); 4] = [
    ("Display calibration.pdf", 2_516_582),
    ("Display notes.txt", 3_276),
    ("display-mockup.png", 849_920),
    ("Display measurements.xlsx", 48_230),
];
/// The most apps of the user's that are shown, and the fewest in all.
const MOST: usize = 7;
const FEWEST: usize = 6;

/// What Search is doing.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
pub enum Scene {
    /// Just opened, in the category it opens in.
    #[default]
    Rest,
    /// Results, the best match first.
    Searching,
    /// Files, still coming in.
    Files,
    /// An app first among the results, with the preview pane.
    Preview,
    Answer,
    Shelf,
    /// The menu of the chosen result.
    Actions,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Shot {
    pub scene: Scene,
    /// The row the pointer is on.
    pub over: Option<usize>,
    pub apps: Vec<App>,
    /// How each control stands now.
    pub controls: Vec<(ControlId, String)>,
    /// The frames of what moves, under the picture.
    pub film: bool,
}
/// An app of the user's, as the page knows it.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct App {
    name: String,
    /// A PNG as a data address.
    icon: Option<String>,
    #[serde(default)]
    open: bool,
}

/// An icon for an app that is made up.
fn badge(r: &Renderer, hue: u32, glyph: Glyph) -> Option<Image> {
    let ground = [
        (0., mix(hue, WHITE, 0.24), 1.),
        (1., mix(hue, INK, 0.3), 1.),
    ];
    r.snapshot(96., 96., 1., |c| {
        c.linear(4., 4., 88., 88., 22., false, &ground);
        c.glyph(glyph, 24., 24., 48., WHITE)
    })
    .ok()
}
/// A stand-in for a capture: a poster, a page or a palette.
pub(super) fn capture(r: &Renderer, n: usize) -> Option<Image> {
    r.snapshot(384., 192., 1., |c| match n {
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
            let hues = [0x2b2d42, 0x6d597a, 0xb56576, 0xe56b6f, 0xeaac8b];
            for (i, hue) in hues.into_iter().enumerate() {
                c.fill(i as f32 * 76.8, 0., 77., 192., 0., hue, 1.)
            }
        }
    })
    .ok()
}
/// What is on the Shelf, the oldest first.
pub(super) fn shelf() -> impl Iterator<Item = artifacts::Artifact> {
    let now = artifacts::now_ms();
    [
        (Made::Shot, "Coast poster, second proof", ""),
        (Made::Note, "What changed in the brief", "The client wants the horizon lower and the type set in one weight. Keep the warm light, lose the gull."),
        (Made::Clip, "Scroll study", ""),
        (Made::Transcript, "Walk home, Tuesday", "Start with the quiet version. If the first page works without the picture, the picture has earned its place."),
        (Made::Shot, "Invoice 1042", ""),
        (Made::Text, "Text from Coast poster", "AFTER THE LAST LIGHT\nA season of films by the sea\nMarch 14 to May 2"),
        (Made::Shot, "Palette, evening", ""),
    ]
    .into_iter()
    .zip(0..)
    .map(move |((kind, title, text), i)| artifacts::Artifact {
        id: i + 1,
        kind,
        at: now - ((6 - i) * 47 + 3) * 60_000,
        title: title.into(),
        text: text.into(),
        file: None,
        w: 1920,
        h: 1080,
        dur_ms: if kind == Made::Clip { 42_000 } else { 0 },
        parent: None,
        pinned: false,
        source_key: None,
        carry: None,
    })
}
/// Put the sample Shelf in it, each capture with its picture.
fn stock(bar: &mut Launcher, r: &Renderer) {
    bar.shelf.store = Some(artifacts::Store::sample(shelf()));
    // The two shots of the coast and the clip are of one poster.
    for (id, n) in [(1, 0), (3, 0), (5, 1), (7, 2)] {
        if let Some(image) = capture(r, n) {
            bar.shelf.cards.insert(id, Arc::new(image));
        }
    }
    bar.shelf.preview = bar.shelf.cards.get(&7).map(|image| (7, image.clone()));
    bar.index_artifacts()
}
/// The user's apps, and some of the kind everybody has where they are few.
/// The icons come back on their own: Search would clear them, and look for
/// more, for as long as it is still being filled.
fn install(bar: &mut Launcher, r: &Renderer, shot: &Shot) -> icons::Cache {
    let mut cache = icons::Cache::new(0, 0, false, None);
    let mut apps = vec![];
    let mut add = |name: &str, open: bool, icon: Option<Image>| {
        let id = format!("app-{}", apps.len());
        if let Some(icon) = icon {
            cache.images.insert(id.clone(), Arc::new(icon));
        }
        apps.push(Application {
            id,
            name: name.into(),
            target: format!("C:\\Program Files\\{name}\\{name}.exe"),
            source: "Start menu",
            windows: if open { vec![(1, 1)] } else { vec![] },
            ..Default::default()
        })
    };
    let own = shot.apps.iter().take(MOST);
    let count = own.len();
    for app in own {
        add(
            &app.name,
            app.open,
            app.icon.as_deref().and_then(picture_at),
        )
    }
    let made = APPS.iter();
    let made = made.filter(|made| shot.apps.iter().all(|a| a.name != made.0));
    for (i, (name, hue, glyph)) in made.take(FEWEST.saturating_sub(count)).enumerate() {
        add(name, count == 0 && i > 3, badge(r, *hue, *glyph))
    }
    if shot.scene != Scene::Rest {
        add(FOUND.0, false, badge(r, FOUND.1, FOUND.2))
    }
    let names: Vec<_> = apps.iter().map(|a| a.name.clone()).collect();
    bar.install(Inventory {
        apps,
        ..Default::default()
    });
    // A day's use, so that there is something to suggest.
    let used: Vec<_> = if shot.scene == Scene::Rest {
        names.iter().take(4).map(String::as_str).collect()
    } else {
        vec![FOUND.0; 3]
    };
    for name in used.into_iter().rev() {
        bar.set(name);
        bar.search.remember(name, day())
    }
    cache
}
fn find(bar: &mut Launcher) {
    bar.set(QUERY);
    let now = artifacts::now_ms();
    for ((name, bytes), i) in FILES.into_iter().zip(1..) {
        let info = search::FileInfo {
            bytes,
            modified_ms: Some(now - i * 12 * 60_000),
        };
        let path = format!("C:/Documents/Studio/{name}");
        let generation = bar.search.generation;
        let place = "Documents  ›  Studio";
        bar.search
            .add_file_with_info(generation, name, &path, place, Some(info))
    }
    bar.place_web_row()
}
/// Search in one scene, as it has come to rest there.
fn set_up(r: &Renderer, set: &Set, hue: u32, shot: &Shot) -> Launcher {
    let mut bar = Launcher::new(true);
    bar.prefs = set.prefs.clone();
    bar.hue = hue;
    for (id, state) in &shot.controls {
        match id {
            ControlId::WiFi => bar.network.has_wifi = true,
            ControlId::Ethernet => {
                bar.network.ethernet = Some(EthernetInfo {
                    name: id.label().into(),
                    connected: true,
                    speed: state.clone(),
                })
            }
            _ => {}
        }
        if let Some(slot) = bar.states.get_mut(settings::slot(*id)) {
            slot.clone_from(state)
        }
    }
    // The microphone's row says which one it is.
    bar.states[settings::slot(ControlId::OutputDevice) + 1] = "Microphone".into();
    let icons = install(&mut bar, r, shot);
    let opens = bar.prefs.search_category;
    bar.clear_session();
    if shot.scene == Scene::Shelf || opens == SearchCategory::Shelf {
        stock(&mut bar, r)
    }
    bar.apply_preview();
    match shot.scene {
        Scene::Rest => bar.choose_category(opens),
        Scene::Searching | Scene::Actions => find(&mut bar),
        Scene::Preview => bar.set(NARROWED),
        Scene::Files => {
            bar.choose_category(SearchCategory::Files);
            find(&mut bar)
        }
        Scene::Answer => bar.set(ASKED),
        Scene::Shelf => bar.choose_category(SearchCategory::Shelf),
    }
    bar.icons = Some(icons);
    bar.preview |= shot.scene == Scene::Preview;
    bar.update(1., true);
    if shot.scene == Scene::Actions {
        bar.show_menu(None);
        bar.update(1., true);
    }
    if let Some(at) = shot.over.and_then(|i| bar.place(i)) {
        // The pointer has just come across it.
        let (x, y) = (at.x + at.w / 2., at.y + at.h / 2.);
        bar.hover.target = Some(Hit::Row(at.i));
        for step in 0..=8 {
            bar.point(Some((x - 90. + 11.25 * step as f32, y)));
            bar.update(1. / 40., false);
        }
    }
    bar
}
/// What stands on Search's panel, and nothing of the panel: the page draws
/// that itself, so that it can grow there too.
pub fn picture(
    r: &Renderer,
    set: &Set,
    [(skin, hue), (menus, _)]: [(Palette, u32); 2],
    shot: &Shot,
    scale: f32,
) -> Option<Still> {
    menu::SKIN.set(menus);
    menu::HOW.set(Manner::new(&menus, &set.prefs, true));
    let mut bar = set_up(r, set, hue, shot);
    let palette = reading(skin);
    let size = (bar.width(), bar.height());
    let rows = bar.visible().filter(|_| shot.scene == Scene::Rest);
    let spots: BTreeMap<_, _> = rows
        .filter(|p| matches!(p.form, Form::Tile | Form::Control))
        .map(|p| (format!("row{}", p.i), [p.x, p.y, p.w, p.h]))
        .collect();
    let coming = shot.scene == Scene::Files;
    if coming {
        // The light is in the middle of the field.
        bar.file_elapsed = 0.31
    }
    let reel = Reel {
        size,
        scale,
        // The mark at the start of the field and the light under it.
        moves: if coming && shot.film {
            vec![[0., 0., size.0, FIELD + 2.]]
        } else {
            vec![]
        },
    };
    let still = reel.shoot(
        r,
        &mut bar,
        |c, bar| bar.draw_content(c, palette),
        |bar| bar.file_elapsed += 1. / PACE,
    )?;
    Some(Still { spots, ..still })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::sample::moment;
    use platform_win::preferences::Preferences;

    fn shot(scene: Scene) -> Shot {
        Shot {
            scene,
            ..Default::default()
        }
    }
    fn draw(r: &Renderer, prefs: &Preferences, shot: &Shot) -> Still {
        let set = Set::of(prefs.clone(), moment((2026, 12, 21), (10, 9)));
        let skin = Palette::for_preferences(prefs.look(SurfaceId::Search), true, prefs, 0x8b7cf6);
        picture(r, &set, [(skin, 0x8b7cf6); 2], shot, 1.).unwrap()
    }
    /// The page draws the panel around the picture, so it goes by the same
    /// measures, and nothing of the panel may be in the picture.
    #[test]
    fn the_page_draws_the_panel_the_picture_stands_on() {
        let page = include_str!("../../../../ui/src/SearchPreview.svelte");
        let foot = HEIGHT - 439.;
        for line in [
            format!("const W = {WIDE}\n"),
            format!("const NARROW = {NARROW}, TALL = {HEIGHT}\n"),
            format!("const FIELD = {FIELD}, FOOT = {foot}, RADIUS = 24\n"),
        ] {
            assert!(page.contains(&line), "{line}")
        }
        let (r, _) = headless(16, 16).unwrap();
        let old = menu::SKIN.get();
        let mut prefs = Preferences {
            preview_pane: false,
            ..Default::default()
        };
        for scene in [
            Scene::Rest,
            Scene::Searching,
            Scene::Files,
            Scene::Preview,
            Scene::Answer,
            Scene::Shelf,
            Scene::Actions,
        ] {
            let still = draw(&r, &prefs, &shot(scene));
            let wide = if scene == Scene::Preview {
                WIDE
            } else {
                NARROW
            };
            assert_eq!(still.size, (wide, HEIGHT), "{scene:?}");
            // Its lower left corner, and the edge beside the list.
            let alpha = |x: usize, y: usize| still.image.pixels[4 * (y * wide as usize + x) + 3];
            let clear = |x, y| alpha(x, y) == 0;
            assert!(clear(3, 480) && clear(4, 300), "{scene:?}");
            assert!(still.strips.is_empty())
        }
        // One line of Search is the field alone, until something is typed.
        prefs.search_compact = true;
        assert_eq!(draw(&r, &prefs, &shot(Scene::Rest)).size, (NARROW, FIELD));
        let typed = draw(&r, &prefs, &shot(Scene::Searching));
        assert_eq!(typed.size, (NARROW, HEIGHT));
        menu::SKIN.set(old)
    }
    /// The apps and controls are the user's, and the pointer finds each.
    #[test]
    fn search_shows_the_apps_and_controls_of_the_page() {
        let (r, _) = headless(16, 16).unwrap();
        let old = menu::SKIN.get();
        let prefs = Preferences::default();
        let icon = badge(&r, 0x3f8be0, Glyph::Image).unwrap();
        let png = render::base64(&encode_png(&icon).unwrap());
        let own = |icon: Option<String>| Shot {
            apps: ["North", "South", "East"]
                .map(|name| App {
                    name: name.into(),
                    icon: icon.clone(),
                    open: name == "East",
                })
                .to_vec(),
            controls: vec![
                (ControlId::Volume, "64%".into()),
                (ControlId::Ethernet, "1 Gbps".into()),
            ],
            ..Default::default()
        };
        let bare = own(None);
        let shown = draw(&r, &prefs, &bare);
        let iconed = own(Some(format!("data:image/png;base64,{png}")));
        assert_ne!(draw(&r, &prefs, &iconed).image.pixels, shown.image.pixels);
        // Tiles in a row and two controls, inside the panel, none on another.
        let spots: Vec<_> = shown.spots.values().collect();
        assert!(spots.len() > 5, "{spots:?}");
        for (i, a) in spots.iter().enumerate() {
            assert!(a[0] >= 0. && a[0] + a[2] <= shown.size.0 && a[3] >= 24.);
            for b in &spots[..i] {
                let apart = a[0] >= b[0] + b[2] - 0.5 || b[0] >= a[0] + a[2] - 0.5;
                assert!(apart || a[1] >= b[1] + b[3] || b[1] >= a[1] + a[3])
            }
        }
        // What the pointer is on is lit. What is still coming in moves.
        let lit = Shot {
            over: Some(2),
            ..bare.clone()
        };
        assert_ne!(draw(&r, &prefs, &lit).image.pixels, shown.image.pixels);
        let film = draw(
            &r,
            &prefs,
            &Shot {
                film: true,
                ..shot(Scene::Files)
            },
        );
        assert_eq!((film.frames > 1, film.strips.len()), (true, 1));
        // The field with the light under it, once for each frame.
        let line = 4 * film.size.0 as usize;
        let (list, field) = (HEIGHT as usize, FIELD as usize + 2);
        let frame = |i: usize| {
            let from = list + i * field;
            &film.image.pixels[from * line..(from + field) * line]
        };
        assert_ne!(frame(0), frame(film.frames / 2));
        menu::SKIN.set(old)
    }
}
