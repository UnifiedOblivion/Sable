//! A whole desktop of the shell in one style, with a day's work on it that is
//! nobody's. Every surface is the shell's own, moved by its own springs. What
//! happens to them is up to each scene.
use super::*;
use crate::side::{actor, Hit, Item, Side};
use crate::widgets::sample::{moment, Set};
use crate::widgets::{desk::draw_sheet, focus::Stage as Session, Widget};
use crate::window_preview::{self, Card, Pose, Rect};
use desk::{Skin, World};
use island::Player;
use land::Land;
use stage::{Backs, Sheet, Shot, Stage, View};
use std::sync::Arc;

/// One display frame.
pub const FRAME: f32 = 1. / 60.;
/// The desktop in the pictures, in its own units. It is a small one, so that
/// what stands on it can be read where a page shows it at half its size.
pub const DESK: (f32, f32) = (1280., 720.);
/// The day it all happens on: a Thursday, a quarter to five.
const DAY: (u16, u16, u16) = (2026, 12, 17);
const HOUR: (u16, u16) = (16, 41);
const MINUTE: u64 = 60_000;

/// A window preview over the Dock, which moves as `Previews` moves it.
pub struct Peek {
    pub card: Card,
    pub tile: usize,
    pub open: bool,
    reveal: Spring,
    grow: Spring,
}
pub struct Desktop {
    pub skin: Skin,
    pub set: Set,
    pub stage: Stage,
    pub view: View,
    /// The empty desktop, and what a glass shows of it.
    wall: Shot,
    backs: Backs,
    pub dock: Dock,
    pub notch: Island,
    pub side: Side,
    pub peek: Option<Peek>,
    pub widgets: Vec<(Widget, (f32, f32))>,
    /// Where the pointer is, and whether its button is down.
    pub pointer: Option<(f32, f32)>,
    /// The Side Notch is there. A scene can do without.
    pub sided: bool,
    pub docked: bool,
    page: Arc<Image>,
}
impl Desktop {
    /// The desktop of a world as `view` shows it, `size` pixels large.
    pub fn new(land: &Land, world: World, view: View, size: (usize, usize)) -> Self {
        let skin = Skin::new(world);
        menu::SKIN.set(skin.popup());
        let stage = Stage::new(&skin.prefs);
        let wall = desk::paint(land, world, view, DESK, size, &stage.r);
        let backs = Backs::of(&wall, skin.back, view.k);
        let mut set = Set::of(skin.prefs.clone(), moment(DAY, HOUR));
        fill(&mut set, land);
        let dock = dock(&stage.r, &skin, &set);
        let notch = notch(&stage.r, &skin, &set);
        let hue = (&skin.palette, skin.hue);
        let items = work(&set, Beat::Asks);
        let side = Side::cast(&stage.r, &skin.prefs, hue, items, set.ms);
        let page = page(&stage.r);
        Self {
            skin,
            set,
            stage,
            view,
            wall,
            backs,
            dock,
            notch,
            side,
            peek: None,
            widgets: vec![],
            pointer: None,
            sided: true,
            docked: true,
            page,
        }
    }
    pub fn widget(&mut self, kind: WidgetKind, size: WidgetSize, face: u8, at: (f32, f32)) {
        let widget = Widget::new(kind, size, Some(face), &self.set.sources());
        self.widgets.push((widget, at))
    }
    /// Give every widget what the set says now.
    pub fn feed(&mut self) {
        for (widget, _) in &mut self.widgets {
            widget.feed(&self.set.sources());
        }
    }
    pub fn dock_at(&self) -> (f32, f32) {
        ((DESK.0 - dock::WIDTH) / 2., DESK.1 - dock::FLOOR)
    }
    pub fn notch_at(&self) -> (f32, f32) {
        (DESK.0 / 2. - 250., 0.)
    }
    pub fn side_at(&self) -> (f32, f32) {
        (0., (DESK.1 - actor::ROOM.1) / 2.)
    }
    /// The middle of an icon on the Dock, on the desktop.
    pub fn icon(&self, i: usize) -> (f32, f32) {
        let (x, y) = self.dock_at();
        (x + self.dock.center(i), y + dock::FLOOR - 34.)
    }
    pub fn spot(&self, hit: Hit) -> Option<(f32, f32)> {
        let ((x, y), (dx, dy)) = (self.side_at(), self.side.spot(hit)?);
        Some((x + dx, y + dy))
    }
    /// Show the windows of the app at this place on the Dock.
    pub fn look_at(&mut self, tile: usize) {
        let app = &self.dock.apps[tile - self.dock.suite_count()];
        let tiles = vec![window_preview::Tile::sample(
            "Lake house, first sketches",
            (1600, 1000),
            false,
        )];
        let edges = (240., 184., 148.);
        let mut card = Card::new(app.name.clone(), app.icon.clone(), tiles, edges, 860.);
        card.tiles[0].front = true;
        self.peek = Some(Peek {
            card,
            tile,
            open: true,
            reveal: Spring::default(),
            grow: Spring::default(),
        })
    }
    /// Move everything on by one display frame.
    pub fn step(&mut self) {
        // The shell moves its springs in small steps.
        const PARTS: usize = 2;
        let dt = FRAME / PARTS as f32;
        let motion = Motion::of(&self.skin.prefs, false);
        for _ in 0..PARTS {
            self.dock.update(dt, false);
            self.notch.update(dt, false);
            self.side.update(dt, false);
            for (widget, _) in &mut self.widgets {
                widget.update(dt, motion, self.skin.palette);
                if widget.lit() {
                    widget.light(dt)
                }
            }
            if let Some(p) = &mut self.peek {
                p.reveal.fade(p.open, 0.16, 0.11, dt, false);
                p.grow
                    .step(if p.open { 1. } else { 0. }, window_preview::GROW, dt, false);
            }
        }
        self.side.breathe(FRAME, false);
        if self.peek.as_ref().is_some_and(|p| !p.open && p.reveal.x <= 0.) {
            self.peek = None
        }
        let _ = self.stage.r.snapshot(1., 1., 1., |c| self.notch.measure_preview(c));
    }
    pub fn settle(&mut self, seconds: f32) {
        for _ in 0..(seconds / FRAME) as usize {
            self.step()
        }
    }
    pub fn draw(&mut self) -> Shot {
        let mut shot = self.wall.clone();
        self.draw_widgets(&mut shot);
        if self.sided {
            self.draw_side(&mut shot)
        }
        if self.docked {
            self.draw_dock(&mut shot)
        }
        self.draw_peek(&mut shot);
        self.draw_notch(&mut shot);
        self.draw_pointer(&mut shot);
        shot
    }
    fn draw_widgets(&mut self, shot: &mut Shot) {
        const KEYS: [&str; 6] = ["w0", "w1", "w2", "w3", "w4", "w5"];
        const PAD: f32 = 28.;
        let skin = self.skin.popup().reading_surface();
        let hue = self.skin.hue;
        for ((widget, at), key) in self.widgets.iter().zip(KEYS) {
            let (w, h, r) = (widget.at.w, widget.at.h, widget.at.r);
            let (x, y) = (PAD, PAD);
            let body = Outline::Round { x, y, w, h, r };
            let draw = |c: &Canvas| {
                c.local(PAD, PAD, 1., || {
                    draw_sheet(c, widget, skin);
                    widget.draw(c, skin, hue)
                })
            };
            let sheet = Sheet {
                key,
                at: (at.0 - PAD, at.1 - PAD),
                size: (w + 2. * PAD, h + 2. * PAD),
                alpha: 1.,
                plates: &[(body, 1., self.skin.back.lens)],
                draw: &draw,
            };
            self.stage.put(shot, self.view, &self.skin, &self.backs, &sheet)
        }
    }
    fn draw_side(&mut self, shot: &mut Shot) {
        let (side, at) = (&self.side, self.side_at());
        let skin = actor::skin(self.skin.palette);
        let sheet = Sheet {
            key: "side",
            at,
            size: actor::ROOM,
            alpha: 1.,
            plates: &[(side.outline(), side.reveal.x, self.skin.back.lens)],
            draw: &|c| side.draw(c, skin, side.tint),
        };
        self.stage.put(shot, self.view, &self.skin, &self.backs, &sheet)
    }
    fn draw_dock(&mut self, shot: &mut Shot) {
        let (dock, p) = (&self.dock, self.skin.palette);
        let mut plates = vec![(dock.outline(), 1., self.skin.back.lens)];
        plates.extend(dock.tip_outline().map(|(o, there)| (o, there, 0.)));
        let time = native::clock_text(self.set.now.wHour, self.set.now.wMinute, {
            self.skin.prefs.clock_format
        });
        let sheet = Sheet {
            key: "dock",
            at: self.dock_at(),
            size: (dock::WIDTH, dock::FLOOR),
            alpha: 1.,
            plates: &plates,
            draw: &|c| dock.draw(c, p, &time),
        };
        self.stage.put(shot, self.view, &self.skin, &self.backs, &sheet)
    }
    fn draw_peek(&mut self, shot: &mut Shot) {
        let Some(peek) = &self.peek else { return };
        const PAD: f32 = 30.;
        let popup = self.skin.popup();
        // It has no blur of its own behind it, so a glass one is thicker.
        let p = Palette {
            alpha: if popup.glass {
                popup.alpha.max(0.92)
            } else {
                popup.alpha
            },
            ..popup
        };
        let (left, top) = self.dock_at();
        let Some((x, y)) = self.dock.anchor(peek.tile) else {
            return;
        };
        let (w, h) = (peek.card.layout.w, peek.card.layout.h);
        let pose = Pose {
            grown: peek.grow.x,
            ..Pose::rest(&peek.card, PAD, PAD, w / 2.)
        };
        let page = &self.page;
        let paint = |c: &Canvas, _, r: Rect| c.image_arc(page, r.x, r.y, r.w, r.h);
        let draw = |c: &Canvas| {
            peek.card.draw_base(c, p, pose);
            peek.card.draw_over(c, p, pose, Some(&paint))
        };
        let sheet = Sheet {
            key: "peek",
            at: (left + x - w / 2. - PAD, top + y - 10. - h - PAD),
            size: (w + 2. * PAD, h + 2. * PAD),
            alpha: peek.reveal.x,
            plates: &[],
            draw: &draw,
        };
        self.stage.put(shot, self.view, &self.skin, &self.backs, &sheet)
    }
    fn draw_notch(&mut self, shot: &mut Shot) {
        let (notch, p) = (&self.notch, self.skin.palette);
        let sheet = Sheet {
            key: "notch",
            at: self.notch_at(),
            size: (500., 290.),
            alpha: 1.,
            plates: &[(notch.outline(), 1., self.skin.back.lens)],
            draw: &|c| notch.draw(c, p),
        };
        self.stage.put(shot, self.view, &self.skin, &self.backs, &sheet)
    }
    fn draw_pointer(&mut self, shot: &mut Shot) {
        let Some((x, y)) = self.pointer else { return };
        let sheet = Sheet {
            key: "pointer",
            at: (x - 8., y - 8.),
            size: (36., 40.),
            alpha: 1.,
            plates: &[],
            draw: &|c| c.local(8., 8., 1., || arrow(c)),
        };
        self.stage.put(shot, self.view, &self.skin, &self.backs, &sheet)
    }
    /// The pointer is here now, over whatever that is.
    pub fn point(&mut self, at: Option<(f32, f32)>) {
        self.pointer = at;
        let left = self.dock_at().0;
        let over = |p: &(f32, f32)| p.1 > DESK.1 - 64.;
        self.dock.hover = at.filter(over).map(|p| p.0 - left);
    }
}

/// An arrow with its tip at the origin: black, with a white edge.
fn arrow(c: &Canvas) {
    use render::Path::Line;
    let tip = [
        Line(0., 17.2),
        Line(4.1, 13.5),
        Line(6.8, 19.8),
        Line(9.7, 18.6),
        Line(7., 12.4),
        Line(12.4, 12.1),
        Line(0., 0.),
    ];
    for (i, a) in [0.05, 0.07, 0.1].into_iter().enumerate() {
        c.stroke(0.4, 1.2, &tip, 0, a, 7. - 2. * i as f32)
    }
    c.stroke(0., 0., &tip, 0xffffff, 1., 2.6);
    c.shape(0., 0., &tip, 0x101014, 1., 0.)
}

/// How far the day's work has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beat {
    Asks,
    Allowed,
    Finished,
}
/// The agents at work, as the monitor would list them.
pub fn sessions(now: u64, beat: Beat) -> Vec<AgentSession> {
    use platform_win::agents::Status::{self, *};
    use AgentHarness::*;
    use AgentHost::{DesktopApp, WindowsTerminal as Terminal};
    let first = match beat {
        Beat::Asks => (Waiting, "May I run the tests?"),
        Beat::Allowed => (Working, "Running the tests"),
        Beat::Finished => (Completed, ""),
    };
    let rows = [
        (first, Claude, Terminal, "Tidy the tide tables", "harbor", 4),
        (
            (Working, "Editing shore.rs"),
            Codex,
            Terminal,
            "Draw the shoreline once",
            "atlas",
            26,
        ),
        (
            (Working, "Reading the field notes"),
            Cursor,
            DesktopApp,
            "Write the guide to the north shore",
            "field-notes",
            7,
        ),
        ((Completed, ""), Claude, Terminal, "Name the new icons", "atlas", 1),
    ];
    let session = |(i, row): (usize, ((Status, &str), _, _, &str, &str, u64))| {
        let ((state, says), harness, host, title, project, minutes) = row;
        AgentSession {
            id: format!("sample-{i}"),
            harness,
            host,
            title: title.into(),
            project: format!(r"C:\Work\{project}"),
            state,
            started_at: now - minutes * 60,
            updated_at: now - minutes * 60,
            activity: if state == Working {
                says.into()
            } else {
                String::new()
            },
            pending_prompt: (state == Waiting).then(|| says.into()),
            approval_id: (state == Waiting).then(|| "sample".into()),
            ..Default::default()
        }
    };
    rows.into_iter().enumerate().map(session).collect()
}
pub fn work(set: &Set, beat: Beat) -> Vec<Item> {
    let mut items = side::items(&sessions(set.ms / 1000, beat), &[], set.ms, true);
    // The same thing keeps its number while its state changes.
    items.sort_by_key(|i| (i.tone != side::Tone::Waiting, i.title != "Tidy the tide tables"));
    items
}

/// What the widgets, the Notch and the Dock have to show.
fn fill(set: &mut Set, land: &Land) {
    let mut w = weather::WeatherReading::sample();
    w.city = "Lucerne".into();
    (w.c, w.feels, w.wind, w.humidity) = (5.2, 3., 8., 61);
    w.range = Some((7., -1.));
    w.rain = Some(10);
    let ahead = [
        (17, WeatherSky::PartlyCloudy, 5., 10),
        (20, WeatherSky::PartlyCloudyNight, 3., 10),
        (23, WeatherSky::ClearNight, 1., 0),
        (2, WeatherSky::ClearNight, 0., 0),
        (5, WeatherSky::Cloudy, -1., 20),
        (8, WeatherSky::ClearDay, 2., 5),
    ];
    for (hour, (at, sky, c, rain)) in w.hours.iter_mut().zip(ahead) {
        (hour.hour, hour.sky, hour.c, hour.rain) = (at, sky, c, Some(rain));
        hour.feels = Some(c - 1.)
    }
    set.weather = Some(w);
    set.player = Player {
        art: Some(cover(land)),
        ..set.player.clone()
    };
    set.agents = Some(sessions(set.ms / 1000, Beat::Asks));
    set.entries.clear()
}
/// The cover of the record that plays: the lake, cut square round its sun.
fn cover(land: &Land) -> Arc<Image> {
    const SIDE: usize = 192;
    let mut pixels = Vec::with_capacity(SIDE * SIDE * 4);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (u, v) = (x as f32 / SIDE as f32, y as f32 / SIDE as f32);
            let s = land.at(0.548 + (u - 0.5) * 0.3, 0.5 + (v - 0.5) * 0.3 * 16. / 9.);
            let [r, g, b] = s.color.map(|c| (c * 255.) as u8);
            pixels.extend([b, g, r, 255])
        }
    }
    Arc::new(Image {
        width: SIDE as u32,
        height: SIDE as u32,
        pixels,
    })
}
/// The window in the preview: a page of notes with a plan of a house.
fn page(r: &Renderer) -> Arc<Image> {
    let (w, h) = (640., 400.);
    let image = r.snapshot(w, h, 1.5, |c| {
        c.fill(0., 0., w, h, 0., 0xfbfaf7, 1.);
        c.fill(0., 0., 150., h, 0., 0xf1efe9, 1.);
        c.text("Lake house", 186., 52., 300., 26., 2, 0x23221f);
        let faint = 0xcfcbc1;
        for (i, wide) in [84., 66., 96., 58., 74.].into_iter().enumerate() {
            c.fill(24., 40. + 26. * i as f32, wide, 7., 3.5, faint, 1.)
        }
        c.fill(14., 86., 122., 24., 6., 0xe3dfd5, 1.);
        c.fill(24., 95., 88., 7., 3.5, 0x8f897b, 1.);
        for (i, wide) in [390., 402., 330.].into_iter().enumerate() {
            c.fill(186., 84. + 18. * i as f32, wide, 7., 3.5, faint, 1.)
        }
        // The plan: walls, a terrace and the way down to the water.
        c.fill(186., 156., 418., 206., 8., 0xe9edf0, 1.);
        let ink = 0x3b5568;
        c.ring(226., 190., 170., 112., 0., ink, 1., 3.);
        c.line(311., 190., 311., 252., 3., ink, 1.);
        c.line(311., 276., 311., 302., 3., ink, 1.);
        c.ring(396., 214., 84., 88., 0., ink, 0.8, 1.5);
        for i in 1..6 {
            let x = 396. + 14. * i as f32;
            c.line(x, 214., x, 302., 1., ink, 0.4)
        }
        c.dot(548., 214., 20., 0xe08a5a, 0.9);
        for i in 0..4 {
            let y = 322. + 9. * i as f32;
            c.line(206., y, 584., y, 1.2, 0x7fa3b8, 0.7)
        }
    });
    Arc::new(image.unwrap())
}
/// The apps on the Dock: a few people know, drawn as plain tiles.
fn apps(r: &Renderer) -> Vec<dock::Tile> {
    let tile = |name: &str, brand: Brand, ground: u32, windows| dock::Tile {
        id: name.into(),
        name: name.into(),
        icon: Some(Arc::new(
            r.snapshot(64., 64., 4., |c| {
                let top = mix(ground, WHITE, 0.1);
                let stops = [(0., top, 1.), (1., ground, 1.)];
                c.linear(2., 2., 60., 60., 15., false, &stops);
                c.brand(brand, 12., 12., 40.)
            })
            .unwrap(),
        )),
        windows,
        kind: ItemKind::App,
        ..Default::default()
    };
    let mut tiles = vec![
        tile("Notion", Brand::Notion, 0xf4f3f0, 1),
        tile("Linear", Brand::Linear, 0x24252b, 0),
        tile("Discord", Brand::Discord, 0x5865f2, 2),
        tile("Slack", Brand::Slack, 0xf6f4f7, 0),
        tile("GitHub", Brand::GitHub, 0x24292f, 1),
    ];
    tiles[0].front = true;
    tiles
}
fn dock(r: &Renderer, skin: &Skin, set: &Set) -> Dock {
    let mut d = Dock::default();
    d.restyle(&skin.prefs);
    d.accent = skin.prefs.accent.ramp().live;
    d.weather = set.weather.as_ref().map(|w| {
        let unit = skin.prefs.temperature_unit;
        (w.sky, preferences::format_temp(w.c, unit))
    });
    d.short_date = "Thu 17".into();
    d.set_apps(apps(r));
    instruments::dress(&mut d, &set.sources());
    d.update(1., true);
    d
}
fn notch(r: &Renderer, skin: &Skin, set: &Set) -> Island {
    let mut n = Island::default();
    App::style_island(&mut n, &skin.prefs, skin.hue);
    n.readout = weather::readout(
        &skin.prefs,
        set.weather.as_ref(),
        native::clock_text(set.now.wHour, set.now.wMinute, skin.prefs.clock_format),
        native::date_text(&set.now),
    );
    let cell = |id: usize, name: &str, value: &str| (id, name.into(), value.into());
    n.controls = vec![
        cell(9, "Volume", "42%"),
        cell(3, "Brightness", "71%"),
        cell(2, "Dark Mode", if skin.palette.light { "Off" } else { "On" }),
    ];
    n.update(1., true);
    let _ = r.snapshot(1., 1., 1., |c| n.measure_preview(c));
    n.update(1., true);
    n
}
/// A session of focus that has this long to run.
pub fn session(set: &mut Set, stage: Session) {
    set.stage(stage)
}
/// The set's clock, `seconds` later.
pub fn later(set: &mut Set, seconds: u64) {
    set.ms += seconds * MINUTE / 60;
    set.now.wMinute = HOUR.1 + (seconds / 60) as u16
}
