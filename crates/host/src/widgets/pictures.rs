//! Pictures of widgets, of the two Notches, of Search and of the Dock for the
//! Settings page: the things themselves, drawn in the user's own style,
//! material and faces, so the page never shows a copy that has gone its own
//! way.
//!
//! The Settings window draws them on a thread of its own. The shell takes no
//! part in it. The thread ends once nothing has been asked for a while.
//!
//! The clock, the date, the battery and the weather are the user's. Notes,
//! agents, music, load and drives are samples.
use super::desk::{draw_sheet, PAD};
use super::sample::{moment, Set};
use super::*;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::mpsc;

/// How long the thread waits for more before it ends.
const IDLE: Duration = Duration::from_secs(15);

/// One picture, under the name the page keeps it by.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Order {
    pub key: String,
    #[serde(flatten)]
    pub what: What,
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum What {
    Notch { notch: Box<notch::sample::Shot> },
    Side { side: side::sample::Shot },
    Search { search: launcher::sample::Shot },
    Dock { dock: dock_sample::Shot },
    Widget(Shot),
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub struct Shot {
    pub kind: WidgetKind,
    #[serde(default)]
    pub size: WidgetSize,
    /// Without one it wears the face of its kind.
    #[serde(default)]
    pub face: Option<u8>,
    /// As a tile of the Hub, without the tile's own body.
    #[serde(default)]
    pub tile: bool,
    /// Half as large, to choose by or to stand on the map.
    #[serde(default)]
    pub half: bool,
    /// As the card above the Dock, which is as tall as what it says.
    #[serde(default)]
    pub card: bool,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct Reading {
    sky: Value,
    c: f32,
    city: String,
}
/// What the page wants drawn, and what it is to look like.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Ask {
    /// Counts up each time the look changes. Pictures of an older look are
    /// not worth finishing.
    pub look: u32,
    /// A second look that the page shows next to its own. Neither puts an
    /// end to the other.
    pub beside: bool,
    pub preferences: Value,
    pub weather: Option<Reading>,
    /// Pixels of the screen to a unit of the page.
    pub scale: f32,
    /// What the compositor does on this PC: `Glass` in the page's snapshot.
    pub glass: bool,
    /// The same moment and the same charge on every PC.
    pub fixed: bool,
    pub orders: VecDeque<Order>,
}
impl Ask {
    fn set(&self) -> Set {
        let bytes = serde_json::to_vec(&self.preferences).unwrap_or_default();
        let prefs = Preferences::restore(&bytes);
        let now = if self.fixed {
            moment((2026, 12, 21), (10, 9))
        } else {
            when::now()
        };
        let mut set = Set::of(prefs, now);
        if !self.fixed {
            set.power = vitals::power().or(set.power);
        }
        if let (Some(here), Some(shown)) = (&self.weather, &mut set.weather) {
            // The hours ahead are a sample, moved to what it is like now.
            let by = here.c - shown.c;
            shown.city = here.city.clone();
            shown.sky = serde_json::from_value(here.sky.clone()).unwrap_or(shown.sky);
            shown.c = here.c;
            shown.feels += by;
            shown.range = shown.range.map(|(most, least)| (most + by, least + by));
            for hour in &mut shown.hours {
                hour.c += by;
                hour.feels = hour.feels.map(|c| c + by)
            }
        }
        set
    }
}

/// A look, ready to draw with.
struct Easel {
    look: u32,
    set: Set,
    /// What the popups wear, as the desktop's widgets do, the Notch, as the
    /// Side Notch does, Search and the Dock.
    skins: [(Palette, u32); 4],
}
impl Easel {
    fn new(ask: &Ask, r: &Renderer) -> Self {
        let set = ask.set();
        let prefs = &set.prefs;
        let theme = (!ask.fixed).then(ContrastTheme::current).flatten();
        let live = prefs.accent.ramp().live;
        r.set_icon_accent(prefs.accent);
        r.set_tools(prefs);
        r.set_pattern(prefs.print_pattern);
        r.set_theme(theme);
        set_corners(prefs.corner_style);
        let surfaces = [
            SurfaceId::Popups,
            SurfaceId::Notch,
            SurfaceId::Search,
            SurfaceId::Dock,
        ];
        let skins = surfaces.map(|surface| {
            let mut look = prefs.look(surface);
            if prefs.reduce_transparency && look.material.is_glass() {
                look.material = Material::Graphite
            }
            let skin = Palette::for_preferences(look, ask.glass, prefs, live);
            let hue = if skin.light {
                prefs.accent_on(surface)
            } else {
                live
            };
            match theme {
                Some(theme) => (skin.themed(theme), theme.highlight),
                None if surface == SurfaceId::Popups => (skin.lifted(), hue),
                None => (skin, hue),
            }
        });
        Self {
            look: ask.look,
            set,
            skins,
        }
    }
    /// The answer to one order: a picture, and what the page has to know of
    /// it. Without a picture there is nothing to know.
    fn answer(&mut self, r: &Renderer, order: &Order, scale: f32) -> Value {
        let (image, more) = self.draw(r, order, scale).unzip();
        let mut answer = more.unwrap_or_else(|| json!({}));
        answer["key"] = json!(order.key);
        answer["url"] = json!(image.as_ref().and_then(data_url));
        json!({"widget_picture":answer})
    }
    fn draw(&mut self, r: &Renderer, order: &Order, scale: f32) -> Option<(Image, Value)> {
        let scale = if scale.is_finite() {
            scale.clamp(1., 3.)
        } else {
            1.
        };
        let told = |still: notch::sample::Still| {
            let more = json!({
                "size":still.size,"spots":still.spots,
                "frames":still.frames,"strips":still.strips
            });
            (still.image, more)
        };
        let [menus, notches, search_skin, dock_skin] = self.skins;
        match &order.what {
            What::Notch { notch } => {
                notch::sample::picture(r, &self.set, notches, notch, scale).map(told)
            }
            What::Search { search } => {
                let skins = [search_skin, menus];
                launcher::sample::picture(r, &self.set, skins, search, scale).map(told)
            }
            What::Dock { dock } => {
                dock.wear(&mut self.set.prefs);
                dock_sample::picture(r, &self.set, [dock_skin, menus], dock, scale)
            }
            What::Side { side } => {
                let (prefs, now) = (&self.set.prefs, self.set.ms);
                side::sample::picture(r, prefs, notches, (side, now), scale).map(told)
            }
            What::Widget(shot) => Some((self.widget(r, shot, scale)?, json!({}))),
        }
    }
    fn widget(&mut self, r: &Renderer, order: &Shot, scale: f32) -> Option<Image> {
        let scale = if order.half { scale / 2. } else { scale };
        let [(sheet, hue), (tile, tile_hue), ..] = self.skins;
        let sheet = sheet.reading_surface();
        menu::SKIN.set(sheet);
        if order.card {
            // A card has no face but the one of its kind.
            if let Some(face) = order.face {
                self.set.prefs.widget_faces.insert(order.kind, face);
            }
            let card = Widget::card(order.kind, menu::WIDTH, &self.set.sources());
            let (w, h) = (card.at.w, card.at.h);
            let draw = |c: &Canvas| {
                c.local(PAD, PAD, 1., || {
                    crate::cards::sheet(c, w, h, CARD, sheet, 18.);
                    card.draw(c, sheet, hue)
                })
            };
            return r.snapshot(w + 2. * PAD, h + 2. * PAD, scale, draw).ok();
        }
        let widget = Widget::new(order.kind, order.size, order.face, &self.set.sources());
        if order.tile {
            let draw =
                |c: &Canvas| draw_tile(c, widget.glance(), order.kind, TILE, None, tile, tile_hue);
            return r.snapshot(TILE.0, TILE.1, scale, draw).ok();
        }
        let (w, h) = (widget.at.w + 2. * PAD, widget.at.h + 2. * PAD);
        let draw = |c: &Canvas| {
            c.local(PAD, PAD, 1., || {
                draw_sheet(c, &widget, sheet);
                widget.draw(c, sheet, hue)
            })
        };
        r.snapshot(w, h, scale, draw).ok()
    }
}

/// Open the thread. Each picture goes to `deliver` as soon as it is drawn.
pub fn open(deliver: impl Fn(Value) + Send + 'static) -> mpsc::Sender<Ask> {
    let (sender, asks) = mpsc::channel();
    std::thread::spawn(move || {
        if let Ok((renderer, _)) = headless(16, 16) {
            while let Ok(ask) = asks.recv_timeout(IDLE) {
                work(ask, &asks, &renderer, &deliver)
            }
        }
    });
    sender
}
fn work(first: Ask, asks: &mpsc::Receiver<Ask>, r: &Renderer, deliver: &impl Fn(Value)) {
    // The page's own look, and one beside it.
    let mut open = vec![first];
    let mut easel: Option<Easel> = None;
    while let Some(ask) = open.first_mut() {
        let Some(order) = ask.orders.pop_front() else {
            open.remove(0);
            continue;
        };
        if easel.as_ref().is_none_or(|e| e.look != ask.look) {
            easel = Some(Easel::new(ask, r))
        }
        if let Some(easel) = &mut easel {
            deliver(easel.answer(r, &order, ask.scale))
        }
        for next in asks.try_iter() {
            match open.iter_mut().find(|a| a.beside == next.beside) {
                Some(ask) if ask.look == next.look => ask.orders.extend(next.orders),
                Some(ask) => *ask = next,
                None => open.push(next),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lists of kinds and faces in the page, read from its source.
    #[test]
    fn the_page_names_the_same_kinds_and_faces() {
        let page = include_str!("../../../../ui/src/shell.ts");
        // Single quotes and bare names, as the page is written, to JSON.
        let list = |name: &str| -> Value {
            let from = page.find(&format!("export const {name}")).unwrap();
            let body = &page[from..];
            let from = body.find("= ").unwrap() + 2;
            let open = body[from..].chars().next().unwrap();
            let close = if open == '{' { "\n}" } else { "]" };
            let to = from + body[from..].find(close).unwrap() + close.len();
            let mut text = body[from..to].replace('\'', "\"");
            for kind in WidgetKind::ALL {
                text = text.replace(&format!(" {kind:?}:"), &format!(" \"{kind:?}\":"))
            }
            serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}\n{text}"))
        };
        let names = |on: fn(WidgetKind) -> bool| {
            let kinds = WidgetKind::ALL.iter().copied();
            json!(kinds.filter(|k| on(*k)).collect::<Vec<_>>())
        };
        let faces = list("WIDGET_FACES");
        let labels = list("WIDGET_NAMES");
        assert_eq!(faces.as_object().unwrap().len(), WidgetKind::ALL.len());
        for kind in WidgetKind::ALL {
            assert_eq!(faces[format!("{kind:?}")], json!(kind.faces()), "{kind:?}");
            assert_eq!(labels[format!("{kind:?}")], kind.label())
        }
        assert_eq!(list("DOCK_WIDGETS"), names(WidgetKind::on_dock));
        assert_eq!(list("HUB_WIDGETS"), names(WidgetKind::on_hub));
        for (name, most) in [
            ("HUB_WIDGETS_MOST", platform_win::widgets::HUB_WIDGETS),
            ("DESK_WIDGETS_MOST", platform_win::widgets::DESK_WIDGETS),
            ("CARD_WIDTH", menu::WIDTH as usize),
        ] {
            assert!(page.contains(&format!("export const {name} = {most}\n")))
        }
    }
    fn ask(look: u32, orders: Value) -> Ask {
        serde_json::from_value(json!({
            "look":look,"preferences":Preferences::default(),"scale":1.,"glass":true,"fixed":true,
            "weather":{"sky":"Rain","c":7.,"city":"Oslo"},"orders":orders
        }))
        .unwrap()
    }
    #[test]
    fn a_picture_is_as_large_as_its_widget_and_an_older_look_is_dropped() {
        let (r, _) = headless(16, 16).unwrap();
        let old = menu::SKIN.get();
        let one = ask(
            1,
            json!([{"key":"a","kind":"Clock","size":"Small","face":1}]),
        );
        let set = one.set();
        let weather = set.weather.as_ref().unwrap();
        assert_eq!((weather.city.as_str(), weather.c), ("Oslo", 7.));
        assert_eq!(weather.sky, WeatherSky::Rain);
        let (image, _) = Easel::new(&one, &r).draw(&r, &one.orders[0], 1.).unwrap();
        let side = (SIDE + 2. * PAD) as u32;
        assert_eq!((image.width, image.height), (side, side));
        assert!(image.pixels.iter().any(|p| *p > 0));
        // The card is as wide as every card, in the face it was asked for.
        let cards = ask(
            1,
            json!([{"key":"a","kind":"Weather","card":true},{"key":"b","kind":"Weather","card":true,"face":2}]),
        );
        let mut easel = Easel::new(&cards, &r);
        let [now, gauge] = [0, 1].map(|i| easel.draw(&r, &cards.orders[i], 1.).unwrap().0);
        let wide = (menu::WIDTH + 2. * PAD) as u32;
        assert_eq!((now.width, gauge.width), (wide, wide));
        assert_ne!(now.pixels, gauge.pixels);

        let (send, asks) = mpsc::channel();
        let many = json!([{"key":"b","kind":"Notes"},{"key":"c","kind":"Media"}]);
        send.send(ask(1, json!([{"key":"d","kind":"Clock","tile":true}])))
            .unwrap();
        send.send(ask(2, json!([{"key":"e","kind":"Battery"}])))
            .unwrap();
        let drawn = std::cell::RefCell::new(vec![]);
        work(ask(1, many), &asks, &r, &|v| {
            let picture = &v["widget_picture"];
            assert!(picture["url"].as_str().unwrap().starts_with("data:image/"));
            drawn
                .borrow_mut()
                .push(picture["key"].as_str().unwrap().to_owned())
        });
        assert_eq!(*drawn.borrow(), ["b", "e"]);

        // A look beside the page's own ends nothing, and is not ended.
        drawn.borrow_mut().clear();
        let mut other = ask(3, json!([{"key":"y","kind":"Clock"}]));
        other.beside = true;
        send.send(other).unwrap();
        let many = json!([{"key":"f","kind":"Clock"},{"key":"g","kind":"Clock"}]);
        work(ask(2, many), &asks, &r, &|v| {
            let key = v["widget_picture"]["key"].as_str().unwrap().to_owned();
            drawn.borrow_mut().push(key)
        });
        assert_eq!(*drawn.borrow(), ["f", "g", "y"]);
        menu::SKIN.set(old)
    }
    /// The page lays its own buttons and frames over the pictures of the two
    /// Notches and of Search, by the places that come with them.
    #[test]
    fn a_picture_of_a_surface_says_where_things_are() {
        let (r, _) = headless(16, 16).unwrap();
        let ask = ask(
            1,
            json!([
                {"key":"rest","notch":{"scene":"Rest"}},
                {"key":"hub","notch":{"scene":"Open","tab":0}},
                {"key":"voice","notch":{"scene":"Listening","film":true}},
                {"key":"lane","notch":{"scene":"Listening","lane":"Ripple","film":true}},
                {"key":"tab","side":{"view":null,"few":true}},
                {"key":"live","side":{"view":"Live","few":false}},
                {"key":"few","side":{"view":"Live","few":true}},
                {"key":"search","search":{"scene":"Rest"}},
                {"key":"files","search":{"scene":"Files","film":true}}
            ]),
        );
        let mut easel = Easel::new(&ask, &r);
        let all: Vec<_> = ask
            .orders
            .iter()
            .map(|o| easel.draw(&r, o, 2.).unwrap())
            .collect();
        let size =
            |i: usize| -> (f32, f32) { serde_json::from_value(all[i].1["size"].clone()).unwrap() };
        let [rest, hub, voice, lane, tab, live, few, search, files] = [0, 1, 2, 3, 4, 5, 6, 7, 8];
        assert!(all[search].1["spots"]["row0"].is_array());
        // A sign has its place in the tab and in the row it travels to.
        for (i, edge) in [(tab, size(tab).0), (live, 54.), (few, 54.)] {
            for k in 0..3 {
                let at = &all[i].1["spots"][format!("sign{k}")];
                let [x, y, w, h]: [f32; 4] = serde_json::from_value(at.clone()).unwrap();
                assert!(x > 0. && x + w < edge && y > 0. && y + h < size(i).1, "{i}")
            }
        }
        assert!(size(rest).0 < size(hub).0 && size(rest).1 < size(hub).1);
        assert!(size(tab).0 < 40. && size(live).0 > 200.);
        assert!(size(few).1 < size(live).1);
        for (i, (image, more)) in all.iter().enumerate() {
            // At rest there may be nothing on it.
            assert!(i == rest || image.pixels.iter().any(|p| *p > 0), "{i}");
            // The picture itself, and every frame under it.
            let strips = more["strips"].as_array().cloned().unwrap_or_default();
            let frames = more["frames"].as_f64().unwrap_or(0.) as f32;
            let tall = strips.iter().fold(size(i).1, |tall, strip| {
                assert_eq!(strip["from"], json!(tall));
                tall + strip["at"][3].as_f64().unwrap() as f32 * frames
            });
            assert_eq!(image.width, (size(i).0 * 2.).ceil() as u32, "{i}");
            assert_eq!(image.height, (tall * 2.).ceil() as u32, "{i}");
            assert_eq!(
                strips.len(),
                [(voice, 2), (lane, 1), (files, 1)]
                    .iter()
                    .find(|s| s.0 == i)
                    .map_or(0, |s| s.1)
            );
        }
        // Five tabs side by side, inside the panel, each large enough to hit.
        let spots = &all[hub].1["spots"];
        let mut left = 0.;
        for tab in 0..5 {
            let at: [f32; 4] = serde_json::from_value(spots[format!("tab{tab}")].clone()).unwrap();
            assert!(
                at[0] >= left && at[2] >= 24. && at[3] >= 24.,
                "{tab} {at:?}"
            );
            left = at[0] + at[2]
        }
        assert!(left < size(hub).0)
    }
    /// An order for the Dock names its instruments, since the look does not:
    /// the page may ask twice in one look for two sets of them.
    #[test]
    fn the_dock_wears_the_instruments_it_is_asked_for() {
        let (r, _) = headless(16, 16).unwrap();
        let pin = json!({
            "id":"a","name":"One","windows":1,"kind":"App","style":null,"open_only":false,"icon":null
        });
        let order = |widgets| {
            json!({"key":"dock","dock":{
                "agents":false,"moment":"10:09","widgets":widgets,"tiles":[pin]
            }})
        };
        let ask = ask(
            1,
            json!([
                order(json!([["Clock", 1]])),
                order(json!([["Weather", 0], ["Clock", 0]]))
            ]),
        );
        let mut easel = Easel::new(&ask, &r);
        let [one, two] = [0, 1].map(|i| {
            let (_, told) = easel.draw(&r, &ask.orders[i], 1.).unwrap();
            told["row"]["cells"].as_array().unwrap().clone()
        });
        assert_eq!((one.len(), two.len()), (1, 2));
        assert_eq!(
            (&one[0][0], &two[0][0]),
            (&json!("Clock"), &json!("Weather"))
        );
        assert_ne!(one[0][2], two[1][2], "a dial is not as wide as digits")
    }
    /// The pictures the page would be sent, for looking at the page without
    /// a shell: `SABLE_ASKS=<file>` holds a list of asks, each with the
    /// folder its pictures go to.
    #[test]
    #[ignore]
    fn pictures_for_the_page() {
        let Some(file) = std::env::var_os("SABLE_ASKS") else {
            return;
        };
        let (r, _) = headless(16, 16).unwrap();
        let old = menu::SKIN.get();
        let asks: Vec<(String, Ask)> =
            serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        for (folder, ask) in asks {
            std::fs::create_dir_all(&folder).unwrap();
            let mut easel = Easel::new(&ask, &r);
            for order in &ask.orders {
                let (image, more) = easel.draw(&r, order, ask.scale).unwrap();
                let to = std::path::Path::new(&folder).join(&order.key);
                std::fs::write(to.with_extension("png"), encode_png(&image).unwrap()).unwrap();
                std::fs::write(to.with_extension("json"), more.to_string()).unwrap()
            }
        }
        menu::SKIN.set(old)
    }
}
