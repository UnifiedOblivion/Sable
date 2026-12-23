//! Pictures of widgets, and of the Side Notch, for the Settings page: the
//! things themselves, drawn in the user's own style, material and faces, so
//! the page never shows a copy that has gone its own way.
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
    Side { side: side::sample::Shot },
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
    set: Set,
    /// What the popups wear, as the desktop's widgets do, and the Notch, as
    /// the Side Notch does.
    skins: [(Palette, u32); 2],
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
        let skins = [SurfaceId::Popups, SurfaceId::Notch].map(|surface| {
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
        Self { set, skins }
    }
    fn draw(&mut self, r: &Renderer, order: &Order, scale: f32) -> Option<Image> {
        let scale = if scale.is_finite() {
            scale.clamp(1., 3.)
        } else {
            1.
        };
        match &order.what {
            What::Side { side } => {
                let shot = (side, self.set.ms);
                side::sample::picture(r, &self.set.prefs, self.skins[1], shot, scale)
            }
            What::Widget(shot) => self.widget(r, shot, scale),
        }
    }
    fn widget(&mut self, r: &Renderer, order: &Shot, scale: f32) -> Option<Image> {
        let scale = if order.half { scale / 2. } else { scale };
        let [(sheet, hue), (tile, tile_hue)] = self.skins;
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
fn work(mut ask: Ask, asks: &mpsc::Receiver<Ask>, r: &Renderer, deliver: &impl Fn(Value)) {
    let mut easel = Easel::new(&ask, r);
    while let Some(order) = ask.orders.pop_front() {
        let url = easel
            .draw(r, &order, ask.scale)
            .and_then(|image| data_url(&image));
        deliver(json!({"widget_picture":{"key":order.key,"url":url}}));
        for next in asks.try_iter() {
            if next.look == ask.look {
                ask.orders.extend(next.orders)
            } else {
                easel = Easel::new(&next, r);
                ask = next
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
        let image = Easel::new(&one, &r).draw(&r, &one.orders[0], 1.).unwrap();
        let side = (SIDE + 2. * PAD) as u32;
        assert_eq!((image.width, image.height), (side, side));
        assert!(image.pixels.iter().any(|p| *p > 0));
        // The card is as wide as every card, in the face it was asked for.
        let cards = ask(
            1,
            json!([{"key":"a","kind":"Weather","card":true},{"key":"b","kind":"Weather","card":true,"face":2}]),
        );
        let mut easel = Easel::new(&cards, &r);
        let [now, gauge] = [0, 1].map(|i| easel.draw(&r, &cards.orders[i], 1.).unwrap());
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
        menu::SKIN.set(old)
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
                let image = easel.draw(&r, order, ask.scale).unwrap();
                let name = format!("{}.png", order.key);
                let to = std::path::Path::new(&folder).join(name);
                std::fs::write(to, encode_png(&image).unwrap()).unwrap()
            }
        }
        menu::SKIN.set(old)
    }
}
