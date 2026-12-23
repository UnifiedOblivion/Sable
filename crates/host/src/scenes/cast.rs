//! A whole desktop of the shell in one style, with a day's work on it that is
//! nobody's. Every surface is the shell's own, moved by its own springs. What
//! happens to them is up to each scene.
use super::*;
use crate::side::{actor, Hit, Item, Side};
use crate::widgets::sample::{moment, Set};
use crate::widgets::{desk::draw_sheet, focus, focus::Focus, Widget};
use crate::window_preview::{self, Card, Pose, Rect};
use desk::{Room, Skin, World};
use island::Player;
use land::Land;
use stage::{Backs, Sheet, Shot, Stage, View};
use std::sync::Arc;

/// One display frame.
pub const FRAME: f32 = 1. / 60.;
/// The desktop in the pictures, in its own units. It is a small one, so that
/// what stands on it can be read where a page shows it at half its size.
pub const DESK: (f32, f32) = (1280., 720.);
const WHOLE: Room = Room {
    size: DESK,
    lake: DESK,
    from: (0., 0.),
};
/// The day it all happens on: a Thursday, a quarter to five.
const DAY: (u16, u16, u16) = (2026, 12, 17);
const HOUR: (u16, u16) = (16, 41);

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
    room: Room,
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
    /// The Side Notch is there, and so are the Dock and the Notch. A scene
    /// can do without.
    pub sided: bool,
    pub docked: bool,
    pub notched: bool,
    /// Search, and where the corner of its window is.
    pub search: Option<(Launcher, (f32, f32))>,
    /// Seconds of a voice that the Notch has heard.
    spoken: f32,
    page: Arc<Image>,
    /// When the picture began, and how much of a second has gone since the
    /// clocks were last moved on.
    began: u64,
    beat: f32,
}
impl Desktop {
    /// The desktop of a world as `view` shows it, `size` pixels large.
    pub fn new(land: &Land, world: World, view: View, size: (usize, usize)) -> Self {
        Self::dressed(land, Skin::new(world), view, size)
    }
    pub fn dressed(land: &Land, skin: Skin, view: View, size: (usize, usize)) -> Self {
        Self::within(land, skin, WHOLE, view, size)
    }
    /// One that may be smaller, for a piece of a desktop with all its parts.
    pub fn within(land: &Land, skin: Skin, room: Room, view: View, size: (usize, usize)) -> Self {
        menu::SKIN.set(skin.popup());
        let stage = Stage::new(&skin.prefs);
        let wall = desk::paint(land, &skin, view, room, size, &stage.r);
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
            began: set.ms,
            beat: 0.,
            skin,
            set,
            stage,
            view,
            room,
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
            notched: true,
            search: None,
            spoken: 0.,
            page,
        }
    }
    pub fn widget(&mut self, kind: WidgetKind, size: WidgetSize, face: u8, at: (f32, f32)) {
        let widget = Widget::new(kind, size, Some(face), &self.set.sources());
        self.widgets.push((widget, at))
    }
    /// The three of them that stand on the right.
    pub fn furnish(&mut self) {
        let (x, y) = (DESK.0 - widgets::LONG - 24., 84.);
        let step = widgets::SIDE + widgets::GAP;
        self.widget(WidgetKind::Clock, WidgetSize::Small, 0, (x + step, y));
        self.widget(WidgetKind::Weather, WidgetSize::Medium, 0, (x, y + step));
        self.widget(WidgetKind::Timer, WidgetSize::Medium, 0, (x, y + 2. * step))
    }
    /// It is `seconds` later: the clocks go on, and a session of focus that
    /// has run out is finished and logged, as the shell does it.
    pub fn pass(&mut self, seconds: u64) {
        let set = &mut self.set;
        set.ms += seconds * 1000;
        let gone = (set.ms - self.began) / 1000;
        set.now.wMinute = HOUR.1 + (gone / 60) as u16;
        set.now.wSecond = (gone % 60) as u16;
        if set.focus.now(set.ms).left == 0 {
            let mut book = notebook::Notebook::default();
            set.focus.finish(&mut book, set.ms);
        }
        self.notch.readout = readout(&self.skin, set);
        for (widget, _) in &mut self.widgets {
            widget.feed(&self.set.sources());
        }
    }
    pub fn dock_at(&self) -> (f32, f32) {
        let (w, h) = self.room.size;
        ((w - dock::WIDTH) / 2., h - dock::FLOOR)
    }
    pub fn notch_at(&self) -> (f32, f32) {
        (self.room.size.0 / 2. - 250., 0.)
    }
    pub fn side_at(&self) -> (f32, f32) {
        (0., (self.room.size.1 - actor::ROOM.1) / 2.)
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
        self.dock.previewing = true;
        self.peek = Some(Peek {
            card,
            tile,
            open: true,
            reveal: Spring::default(),
            grow: Spring::default(),
        })
    }
    /// The apps on the Dock are at work: one starts, one asks for its user,
    /// and one has an agent in it.
    pub fn work_on_dock(&mut self) {
        let cursor = tile(&self.stage.r, "Cursor", Brand::Cursor, 1);
        let d = &mut self.dock;
        d.agent_now = self.set.ms / 1000;
        d.agents = sessions(d.agent_now, Beat::Asks).into();
        let mut apps = d.apps.clone();
        apps[2].asks = true;
        apps[3] = cursor;
        d.set_apps(apps);
        d.update(1., true);
        // A press starts the one that is not open, once all have their place.
        let i = d.suite_count() + 1;
        let (x, y) = (d.center(i), dock::FLOOR - 34.);
        d.start(x, y);
        d.finish(x, y);
        d.hover = None
    }
    pub fn look_away(&mut self) {
        self.dock.previewing = false;
        if let Some(p) = &mut self.peek {
            p.open = false
        }
    }
    /// Search stands ready with its corner here, and knows the apps on the
    /// Dock.
    pub fn searching(&mut self, at: (f32, f32)) {
        let icon = |t: &dock::Tile| Some((t.name.clone(), t.icon.clone()?));
        let apps: Vec<_> = self.dock.apps.iter().filter_map(icon).collect();
        let bar = Launcher::cast(&self.skin.prefs, self.skin.hue, &apps);
        self.search = Some((bar, at))
    }
    pub fn typed(&mut self, query: &str) {
        if let Some((bar, _)) = &mut self.search {
            bar.typed(query)
        }
    }
    /// The session of focus has this many seconds to run.
    pub fn leave(&mut self, seconds: u64) {
        // The sample's has nine and a half minutes. This one began earlier.
        const SAMPLE: u64 = 9 * 60 + 32;
        let begun = self.set.ms - (SAMPLE - seconds) * 1000;
        self.set.focus = Focus::sample(focus::Stage::Running, begun);
        self.pass(0)
    }
    pub fn wear(&mut self, which: usize, face: u8) {
        let widget = &mut self.widgets[which].0;
        widget.wear(widget.at.size, Some(face), &self.set.sources())
    }
    /// A picture that was taken is this far on its way to the Notch.
    pub fn fly(&mut self, shot: &mut Shot, picture: &Arc<Image>, pose: capture::flight::Pose) {
        let k = self.view.k;
        let (w, h) = (
            picture.width as f32 * pose.k / k,
            picture.height as f32 * pose.k / k,
        );
        let r = 8. * pose.k;
        let draw = |c: &Canvas| {
            c.rounded_image_arc(picture, 2., 2., w, h, r, false);
            c.ring(2., 2., w, h, r, INK, 0.6, 1.)
        };
        let sheet = Sheet {
            key: "flight",
            at: (self.view.x + pose.x / k - 2., self.view.y + pose.y / k - 2.),
            size: (w + 4., h + 4.),
            alpha: pose.alpha,
            plates: &[],
            draw: &draw,
        };
        self.stage
            .put(shot, self.view, &self.skin, &self.backs, &sheet)
    }
    /// Lay the mark and the name over a picture, their middle here.
    pub fn sign(
        &mut self,
        shot: &mut Shot,
        mark: &Arc<Image>,
        (x, y): (f32, f32),
        w: f32,
        alpha: f32,
    ) {
        let h = w * mark.height as f32 / mark.width as f32;
        let sheet = Sheet {
            key: "mark",
            at: (x - w / 2., y - h / 2.),
            size: (w, h),
            alpha,
            plates: &[],
            draw: &|c| c.image_arc(mark, 0., 0., w, h),
        };
        self.stage
            .put(shot, self.view, &self.skin, &self.backs, &sheet)
    }
    /// Write a name on a strip `h` high under the desktop, which is made of
    /// what the surfaces are, with a point of the accent before it.
    pub fn label(&mut self, shot: &mut Shot, name: &str, h: f32) {
        const SIZE: f32 = 26.;
        let ((w, top), p, hue) = (self.room.size, self.skin.palette, self.skin.hue);
        let middle = h / 2.;
        let draw = |c: &Canvas| {
            c.fill(0., 0., w + 1., h + 1., 0., p.base, 1.);
            let long = c.measure(name, SIZE, 1);
            let x = (w - long - 20.) / 2.;
            c.dot(x + 5., middle, 5., hue, 1.);
            c.text(
                name,
                x + 20.,
                middle - SIZE * 0.09,
                long + 4.,
                SIZE,
                1,
                p.ink(),
            )
        };
        let sheet = Sheet {
            key: "label",
            at: (0., top),
            size: (w, h),
            alpha: 1.,
            plates: &[],
            draw: &draw,
        };
        self.stage
            .put(shot, self.view, &self.skin, &self.backs, &sheet)
    }
    /// The Notch has heard enough, and goes back to rest.
    pub fn heard(&mut self) {
        let n = &mut self.notch;
        (n.state, n.mood) = (State::Rest, avatar::Mood::Idle);
        (n.live_preview, n.spectrum, n.energy) = (None, None, None)
    }
    /// The Notch listens. These words are certain, and these are not yet.
    pub fn hears(&mut self, text: &str, interim: &str) {
        let n = &mut self.notch;
        (n.state, n.mood) = (State::Active, avatar::Mood::Listening);
        n.live_preview = Some(island::LivePreview {
            label: "Live dictation".into(),
            text: text.into(),
            interim: interim.into(),
            style: n.style_label.into(),
            streaming: true,
        })
    }
    /// The first of the agents at work is this far.
    pub fn agents(&mut self, beat: Beat) {
        self.side.now_ms = self.set.ms;
        self.side.told(work(&self.set, beat))
    }
    /// Look at another part of the desktop, or at it from nearer by.
    pub fn look(&mut self, land: &Land, view: View) {
        let size = (self.wall.w, self.wall.h);
        self.view = view;
        self.wall = desk::paint(land, &self.skin, view, self.room, size, &self.stage.r);
        self.backs = Backs::of(&self.wall, self.skin.back, view.k)
    }
    /// Move everything on by one display frame, and the clocks with it.
    pub fn live(&mut self) {
        self.beat += FRAME;
        if self.beat >= 1. - FRAME / 2. {
            self.beat -= 1.;
            self.pass(1)
        }
        self.step()
    }
    /// Move everything on by one display frame.
    pub fn step(&mut self) {
        // The shell moves its springs in small steps.
        const PARTS: usize = 2;
        let dt = FRAME / PARTS as f32;
        let motion = Motion::of(&self.skin.prefs, false);
        if self.notch.mood == avatar::Mood::Listening {
            self.spoken += FRAME;
            let (bands, loud) = crate::notch::sample::speech(self.spoken);
            (self.notch.spectrum, self.notch.energy) = (Some(bands), Some(loud));
            self.notch.elapsed = self.spoken
        }
        for _ in 0..PARTS {
            if let Some((bar, _)) = &mut self.search {
                bar.update(dt, false);
            }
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
                p.grow.step(
                    if p.open { 1. } else { 0. },
                    window_preview::GROW,
                    dt,
                    false,
                );
            }
        }
        self.side.breathe(FRAME, false);
        if self
            .peek
            .as_ref()
            .is_some_and(|p| !p.open && p.reveal.x <= 0.)
        {
            self.peek = None
        }
        let _ = self
            .stage
            .r
            .snapshot(1., 1., 1., |c| self.notch.measure_preview(c));
    }
    pub fn settle(&mut self, seconds: f32) {
        for _ in 0..(seconds / FRAME) as usize {
            self.step()
        }
    }
    pub fn draw(&mut self) -> Shot {
        let mut shot = self.surfaces();
        self.draw_pointer(&mut shot);
        shot
    }
    /// All of it but the pointer.
    pub fn surfaces(&mut self) -> Shot {
        let mut shot = self.wall.clone();
        self.draw_widgets(&mut shot);
        if self.sided {
            self.draw_side(&mut shot)
        }
        if self.docked {
            self.draw_dock(&mut shot)
        }
        self.draw_peek(&mut shot);
        if self.notched {
            self.draw_notch(&mut shot)
        }
        self.draw_search(&mut shot);
        shot
    }
    fn draw_search(&mut self, shot: &mut Shot) {
        let Some((bar, at)) = &self.search else {
            return;
        };
        let p = self.skin.palette;
        // It lies over everything, so its glass shows all of that.
        let backs = Backs::of(shot, self.skin.back, self.view.k);
        let sheet = Sheet {
            key: "search",
            at: *at,
            size: launcher::actor::ROOM,
            alpha: 1.,
            plates: &[(bar.outline(), 1., self.skin.back.lens)],
            draw: &|c| bar.draw(c, p),
        };
        self.stage.put(shot, self.view, &self.skin, &backs, &sheet)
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
            self.stage
                .put(shot, self.view, &self.skin, &self.backs, &sheet)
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
        self.stage
            .put(shot, self.view, &self.skin, &self.backs, &sheet)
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
        self.stage
            .put(shot, self.view, &self.skin, &self.backs, &sheet)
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
        self.stage
            .put(shot, self.view, &self.skin, &self.backs, &sheet)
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
        self.stage
            .put(shot, self.view, &self.skin, &self.backs, &sheet)
    }
    pub fn draw_pointer(&mut self, shot: &mut Shot) {
        let Some((x, y)) = self.pointer else { return };
        let sheet = Sheet {
            key: "pointer",
            at: (x - 8., y - 8.),
            size: (36., 40.),
            alpha: 1.,
            plates: &[],
            draw: &|c| c.local(8., 8., 1., || arrow(c)),
        };
        self.stage
            .put(shot, self.view, &self.skin, &self.backs, &sheet)
    }
    /// The pointer is here now, over whatever that is.
    pub fn point(&mut self, at: Option<(f32, f32)>) {
        self.pointer = at;
        let on = |(left, top): (f32, f32)| at.map(|(x, y)| (x - left, y - top));
        let over = |p: &(f32, f32)| p.1 > dock::FLOOR - 64.;
        self.dock.hover = on(self.dock_at()).filter(over).map(|p| p.0);
        self.notch.hover.target = on(self.notch_at()).and_then(|(x, y)| self.notch.control(x, y));
        self.side.over = on(self.side_at()).and_then(|(x, y)| self.side.hit(x, y))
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
    use platform_win::agents::Status::*;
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
            "Write the harbor guide",
            "field-notes",
            7,
        ),
        (
            (Completed, ""),
            Claude,
            Terminal,
            "Name the new icons",
            "atlas",
            1,
        ),
    ];
    let all = rows.into_iter().enumerate();
    all.map(|(i, row)| {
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
    })
    .collect()
}
pub fn work(set: &Set, beat: Beat) -> Vec<Item> {
    let mut items = side::items(&sessions(set.ms / 1000, beat), &[], set.ms, true);
    // The same thing keeps its number while its state changes.
    items.sort_by_key(|i| {
        (
            i.tone != side::Tone::Waiting,
            i.title != "Tidy the tide tables",
        )
    });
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
    let hour = 3_600_000;
    let notes = [
        ("Call the printer about the map", 2 * hour),
        ("Ferry to the north shore", 17 * hour),
        ("Return the tide tables", 43 * hour),
        ("Water the plants", 0),
    ];
    let note = |(i, (body, due)): (usize, (&str, u64))| notebook::Entry {
        id: 1 + i as u64,
        body: body.into(),
        due: if due > 0 { set.ms + due } else { 0 },
        ..Default::default()
    };
    set.entries = notes.into_iter().enumerate().map(note).collect()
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
        c.text("Lake house", 186., 52., 300., 26., 1, 0x23221f);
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
/// An app on the Dock, as the shell draws its mark elsewhere.
fn tile(r: &Renderer, name: &str, brand: Brand, windows: usize) -> dock::Tile {
    let icon = r.snapshot(64., 64., 4., |c| c.brand(brand, 2., 2., 60.));
    dock::Tile {
        id: name.into(),
        name: name.into(),
        icon: Some(Arc::new(icon.unwrap())),
        windows,
        kind: ItemKind::App,
        ..Default::default()
    }
}
/// The apps on the Dock: a few people know.
fn apps(r: &Renderer) -> Vec<dock::Tile> {
    let mut tiles = vec![
        tile(r, "Notion", Brand::Notion, 1),
        tile(r, "Linear", Brand::Linear, 0),
        tile(r, "Discord", Brand::Discord, 2),
        tile(r, "Slack", Brand::Slack, 0),
        tile(r, "GitHub", Brand::GitHub, 1),
    ];
    tiles[0].front = true;
    tiles
}
fn dock(r: &Renderer, skin: &Skin, set: &Set) -> Dock {
    let mut d = Dock::default();
    d.restyle(&skin.prefs);
    d.accent = skin.hue;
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
/// The Notch's line at rest.
fn readout(skin: &Skin, set: &Set) -> island::Readout {
    weather::readout(
        &skin.prefs,
        set.weather.as_ref(),
        native::clock_text(set.now.wHour, set.now.wMinute, skin.prefs.clock_format),
        native::date_text(&set.now),
    )
}
fn notch(r: &Renderer, skin: &Skin, set: &Set) -> Island {
    let mut n = Island::default();
    App::style_island(&mut n, &skin.prefs, skin.hue);
    n.readout = readout(skin, set);
    let cell = |id: usize, name: &str, value: &str| (id, name.into(), value.into());
    n.controls = vec![
        cell(9, "Volume", "42%"),
        cell(3, "Brightness", "71%"),
        cell(
            2,
            "Dark Mode",
            if skin.palette.light { "Off" } else { "On" },
        ),
    ];
    n.update(1., true);
    let _ = r.snapshot(1., 1., 1., |c| n.measure_preview(c));
    n.update(1., true);
    n
}
