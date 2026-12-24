//! Every surface as the shell draws it into the memory it hands to Windows:
//! in each style and material, at four display scales, still and moving. One
//! build can so be held against another to the last bit.
//!
//! `SABLE_PIXELS=<folder> cargo test --locked -p sable --bin sable --
//! --ignored pixels_of_every_surface`
//!
//! It writes `pixels.txt`: a line for each picture with its name, its size
//! and a sum of its bytes. `SABLE_PIXELS_PNG=1` keeps the stills as well, and
//! `SABLE_PIXELS_PART=dither/lightliquidglass` draws the looks that begin so.
//! Nothing is shown: the display it draws for stands far outside the desktop.
use super::*;
use std::{fmt::Write, path::PathBuf, sync::Arc};

pub const STYLES: [InterfaceStyle; 3] = [
    InterfaceStyle::Sable,
    InterfaceStyle::Dither,
    InterfaceStyle::Focus,
];
pub const MATERIALS: [Material; 6] = [
    Material::PitchObsidian,
    Material::PureObsidian,
    Material::Graphite,
    Material::LiquidGlass,
    Material::DarkLiquidGlass,
    Material::LightLiquidGlass,
];
pub const SCALES: [f32; 4] = [1., 1.25, 1.5, 2.];
const STEP: f32 = 1. / 60.;

/// What a picture comes to: the same bytes, the same number.
fn sum(bytes: &[u8]) -> u64 {
    let (words, rest) = bytes.as_chunks::<8>();
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for w in words {
        h = (h ^ u64::from_le_bytes(*w)).wrapping_mul(0x0000_0100_0000_01b3);
        h ^= h >> 29
    }
    for b in rest {
        h = (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3)
    }
    h
}
/// The pictures of one run.
pub struct Book {
    lines: String,
    folder: PathBuf,
    kept: bool,
    /// Style, material and scale, before each name.
    look: String,
    /// Whether what moves is wanted in this look.
    pub films: bool,
}
impl Book {
    fn open() -> Self {
        let folder: PathBuf = std::env::var_os("SABLE_PIXELS")
            .expect("SABLE_PIXELS names the folder")
            .into();
        std::fs::create_dir_all(&folder).unwrap();
        Self {
            lines: String::new(),
            folder,
            kept: std::env::var_os("SABLE_PIXELS_PNG").is_some(),
            look: String::new(),
            films: true,
        }
    }
    fn line(&mut self, name: &str, b: RECT, pixels: &[u8]) {
        let (w, h) = (b.right - b.left, b.bottom - b.top);
        assert_eq!(pixels.len(), (w * h * 4) as usize, "{name}");
        writeln!(
            self.lines,
            "{}/{name} {w}x{h} {:016x}",
            self.look,
            sum(pixels)
        )
        .unwrap()
    }
    pub fn still(&mut self, name: &str, b: RECT, cache: &Option<Cache>) {
        let pixels = cache.as_ref().unwrap().pixels();
        self.line(name, b, pixels);
        if self.kept {
            let image = Image {
                width: (b.right - b.left) as u32,
                height: (b.bottom - b.top) as u32,
                pixels: pixels.to_vec(),
            };
            let file = format!("{}-{name}.png", self.look.replace('/', "-"));
            std::fs::write(self.folder.join(file), encode_png(&image).unwrap()).unwrap()
        }
    }
    /// A frame of something that moves.
    pub fn frame(&mut self, name: &str, n: usize, b: RECT, cache: &Option<Cache>) {
        self.line(
            &format!("{name}-{n:02}"),
            b,
            cache.as_ref().unwrap().pixels(),
        )
    }
    fn close(self) {
        std::fs::write(self.folder.join("pixels.txt"), self.lines).unwrap()
    }
}

fn display(scale: f32) -> screens::Display {
    let rect = RECT {
        left: 20_000,
        top: 10_000,
        right: 20_000 + (2560. * scale) as i32,
        bottom: 10_000 + (1440. * scale) as i32,
    };
    screens::Display {
        key: MonitorKey {
            name: "Sample".into(),
            path: "sample".into(),
            ..Default::default()
        },
        name: "Sample".into(),
        screen: rect,
        work: rect,
        scale,
        primary: true,
    }
}
fn picture(r: &Renderer, hue: u32, brand: Brand) -> Arc<Image> {
    let image = r.snapshot(64., 64., 1., |c| {
        c.fill(4., 4., 56., 56., 14., hue, 1.);
        c.brand(brand, 14., 14., 36.)
    });
    Arc::new(image.unwrap())
}
fn tiles(r: &Renderer) -> Vec<dock::Tile> {
    let apps = [
        ("Discord", Brand::Discord, 0x5865f2),
        ("Linear", Brand::Linear, 0x24252b),
        ("Claude", Brand::Claude, 0xe8d9c9),
        ("T3 Code", Brand::T3Code, 0x1b1b1f),
        ("Slack", Brand::Slack, 0xf6f4f7),
        ("Notion", Brand::Notion, 0xfafafa),
        ("GitHub", Brand::GitHub, 0x24292f),
        ("Cursor", Brand::Cursor, 0x101014),
    ];
    let tile = |(i, (name, brand, hue)): (usize, (&str, Brand, u32))| dock::Tile {
        id: name.into(),
        name: name.into(),
        icon: Some(picture(r, hue, brand)),
        windows: [1, 0, 2, 1, 0, 3, 1, 0][i],
        front: i == 2,
        ..Default::default()
    };
    apps.into_iter().enumerate().map(tile).collect()
}
fn session(id: &str, state: AgentStatus) -> AgentSession {
    AgentSession {
        id: id.into(),
        host: AgentHost::T3Code,
        state,
        title: format!("Task {id}"),
        started_at: 1_700_000_000,
        updated_at: 1_700_000_100,
        ..Default::default()
    }
}

/// The Dock and the Notch of a shell that writes nothing, so its clock and
/// its steps are the same in every run.
struct Desk {
    app: App,
    tiles: Vec<dock::Tile>,
}
impl Desk {
    fn new() -> Self {
        let mut app = App::create(false).unwrap();
        app.displays = Some(vec![display(1.)]);
        app.layout().unwrap();
        let tiles = tiles(&app.renderer);
        Self { app, tiles }
    }
    fn dress(&mut self, style: InterfaceStyle, material: Material, scale: f32) {
        let app = &mut self.app;
        app.displays = Some(vec![display(scale)]);
        app.bar.prefs = Preferences {
            interface_style: style,
            material,
            surface_overrides: false,
            follow_windows_motion: false,
            follow_windows_transparency: false,
            show_clock: true,
            show_weather: true,
            dock_suite: DockSuiteIcons::all(true),
            // Half of the looks move calmly.
            balanced_motion: material.is_glass(),
            ..Default::default()
        };
        app.agents.rows = Arc::from([]);
        app.reset_islands();
        app.bar.set("");
        app.layout().unwrap();
        let (surface, dock) = app.screens[0].dock.as_mut().unwrap();
        *dock = Dock::default();
        dock.restyle(&app.bar.prefs);
        dock.accent = app.bar.prefs.accent_on(SurfaceId::Dock);
        dock.short_date = "Thu 17".into();
        dock.weather = Some((WeatherSky::PartlyCloudy, "72°F".into()));
        dock.set_apps(self.tiles.clone());
        dock.agent_now = 1_700_000_160;
        dock.update(1., true);
        surface.dirty = false;
        surface.motion = false;
        let island = app.screens[0].island_mut();
        island.readout = island::Readout {
            time: "9:41 AM".into(),
            date: "Thu 17".into(),
            sky: Some(WeatherSky::PartlyCloudy),
            temp: "72°F".into(),
            ..Default::default()
        };
        island.agents.now = 1_700_000_160;
        island.update(1., true);
    }
    fn dock(&mut self, book: &mut Book, name: &str, change: impl FnOnce(&mut Dock)) {
        let dock = self.app.dock_mut();
        change(dock);
        dock.update(1., true);
        dock.update(0., false);
        self.app.rest_dock(0).unwrap();
        let s = self.app.screens[0].dock_surface();
        book.still(name, s.bounds, &s.cache)
    }
    fn notch(&mut self, book: &mut Book, name: &str, change: impl FnOnce(&mut Island)) {
        let island = self.app.island_mut();
        change(island);
        island.update(1., true);
        // What is measured while it is drawn takes its place on the next.
        self.app.rest_notch(0).unwrap();
        self.app.island_mut().update(1., true);
        self.app.rest_notch(0).unwrap();
        let s = self.app.screens[0].notch_surface();
        book.still(name, s.bounds, &s.cache)
    }
    /// `count` frames of the loop's own drawing after a change.
    fn film(&mut self, book: &mut Book, name: &str, count: usize, change: impl FnOnce(&mut App)) {
        if !book.films {
            return;
        }
        change(&mut self.app);
        for n in 0..count {
            self.app.tick(STEP).unwrap();
            let screen = &self.app.screens[0];
            for (part, s) in [
                ("dock", screen.dock_surface()),
                ("notch", screen.notch_surface()),
            ] {
                if s.motion || n == 0 {
                    book.frame(&format!("{name}-{part}"), n, s.bounds, &s.cache)
                }
            }
        }
    }
    fn docks(&mut self, book: &mut Book) {
        use AgentStatus::*;
        self.dock(book, "dock-rest", |_| {});
        self.dock(book, "dock-wave", |d| d.hover = Some(d.center(6)));
        self.dock(book, "dock-end", |d| d.hover = Some(d.center(0)));
        self.dock(book, "dock-asks", |d| {
            d.hover = None;
            d.apps[4].asks = true
        });
        self.dock(book, "dock-few", |d| d.apps[4].asks = false);
        for state in [Working, Waiting, Completed, Error] {
            self.dock(book, &format!("dock-agent-{state:?}"), |d| {
                d.agents = Arc::from([session("a", state)])
            })
        }
        // An agent at work: its lights are drawn over a picture of the rest.
        self.film(book, "dock-lights", 24, |app| {
            app.dock_mut().agents = Arc::from([session("a", Working)]);
            app.screens[0].dock_surface_mut().dirty = true
        });
        self.film(book, "dock-comes", 16, |app| {
            let dock = app.dock_mut();
            dock.agents = Arc::from([]);
            dock.hover = Some(dock.center(5));
            app.screens[0].dock_surface_mut().dirty = true
        });
        self.film(book, "dock-goes", 24, |app| {
            app.dock_mut().hover = None;
            app.screens[0].dock_surface_mut().dirty = true
        });
        self.film(book, "dock-drag", 16, |app| {
            let dock = app.dock_mut();
            let (from, to) = (dock.center(5), dock.center(8));
            dock.start(from, dock::FLOOR - 20.);
            dock.pointer(from + 20., dock::FLOOR - 24.);
            dock.pointer(to, dock::FLOOR - 60.);
            app.screens[0].dock_surface_mut().dirty = true
        });
        self.film(book, "dock-drop", 20, |app| {
            app.dock_mut().cancel();
            app.dock_mut().hover = None;
            app.screens[0].dock_surface_mut().dirty = true
        })
    }
    fn notches(&mut self, book: &mut Book) {
        let player = island::Player {
            title: "Evening Walk".into(),
            artist: "Sample".into(),
            duration: 240.,
            position: 61.,
            rate: 1.,
            ..Default::default()
        };
        self.notch(book, "notch-rest", |_| {});
        self.notch(book, "notch-near", |i| {
            i.hover.target = Some(island::Control::Expand)
        });
        self.notch(book, "notch-glance", |i| {
            i.hover.target = None;
            i.state = State::Glance;
            i.notice = Some("Saved to Shelf".into())
        });
        self.notch(book, "notch-voice", |i| {
            i.notice = None;
            i.state = State::Active;
            i.mood = avatar::Mood::Listening;
            i.energy = Some(0.6);
            i.spectrum = Some(std::array::from_fn(|n| 0.5 + 0.4 * (n as f32).sin()))
        });
        for tab in 0..5 {
            self.notch(book, &format!("notch-view-{tab}"), |i| {
                i.state = State::Expanded;
                i.tab = tab;
                i.set_player(player.clone());
                i.agents.rows = Arc::from([
                    session("a", AgentStatus::Working),
                    session("b", AgentStatus::Waiting),
                ])
            })
        }
        self.film(book, "notch-shuts", 24, |app| {
            let island = app.island_mut();
            (island.tab, island.state) = (0, State::Rest);
            app.screens[0].notch_surface_mut().dirty = true
        });
        self.film(book, "notch-lights", 24, |app| {
            app.island_mut().set_player(Default::default());
            app.screens[0].notch_surface_mut().dirty = true
        });
        self.film(book, "notch-music", 40, |app| {
            let island = app.island_mut();
            island.agents.rows = Arc::from([]);
            island.set_player(player.clone());
            app.screens[0].notch_surface_mut().dirty = true
        });
        self.film(book, "notch-opens", 30, |app| {
            app.island_mut().state = State::Expanded;
            app.screens[0].notch_surface_mut().dirty = true
        });
        self.film(book, "notch-turns", 24, |app| {
            app.island_mut().tab = 3;
            app.screens[0].notch_surface_mut().dirty = true
        });
        self.film(book, "notch-back", 24, |app| {
            let island = app.island_mut();
            (island.tab, island.state) = (0, State::Rest);
            island.set_player(Default::default());
            app.screens[0].notch_surface_mut().dirty = true
        })
    }
    fn menus(&mut self, book: &mut Book) {
        let mut x = self.app.dock().center(6);
        for name in ["menu-tile", "menu-dock"] {
            self.app.prepare_surface_popup(x).unwrap();
            for n in 0..30 {
                self.app.paint_popup(STEP).unwrap();
                let s = &self.app.menu;
                if book.films && s.motion {
                    book.frame(name, n, s.bounds, &s.cache)
                }
            }
            let s = &self.app.menu;
            book.still(name, s.bounds, &s.cache);
            self.app.dismiss_popup();
            for n in 0..40 {
                self.app.paint_popup(STEP).unwrap();
                if self.app.exiting_popup.is_none() {
                    break;
                }
                let s = &self.app.menu;
                if book.films {
                    book.frame(&format!("{name}-goes"), n, s.bounds, &s.cache)
                }
            }
            x = self.app.dock().layout().left + 4.
        }
    }
    fn search(&mut self, book: &mut Book) {
        for (name, query, pane) in [
            ("home", "", false),
            ("results", "display", false),
            ("pane", "display", true),
            ("sum", "(1280 * 720) / 1024", false),
        ] {
            let bar = &mut self.app.bar;
            bar.preview = pane;
            bar.set(query);
            bar.update(1., true);
            bar.reveal = Spring::new(1.);
            let home = self.app.search_monitor();
            self.app.place_search(home);
            self.app.rest(SEARCH).unwrap();
            let s = &self.app.search;
            book.still(&format!("search-{name}"), s.bounds, &s.cache)
        }
        self.app.bar.show_menu(None);
        for n in 0..12 {
            self.app.bar.update(STEP, false);
            self.app.rest(SEARCH).unwrap();
            let s = &self.app.search;
            book.frame("search-actions", n, s.bounds, &s.cache)
        }
        self.app.bar.dismiss_menu();
        self.app.bar.preview = false;
        self.app.bar.set("")
    }
}

#[test]
#[ignore = "writes to SABLE_PIXELS"]
fn pixels_of_every_surface() {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() };
    let mut book = Book::open();
    let mut desk = Desk::new();
    let part = std::env::var("SABLE_PIXELS_PART").unwrap_or_default();
    for style in STYLES {
        for material in MATERIALS {
            for scale in SCALES {
                book.look = format!("{style:?}/{material:?}/{:.0}", scale * 100.).to_lowercase();
                if !book.look.starts_with(&part) {
                    continue;
                }
                // What moves is filmed at 100% on a solid and on two glasses.
                // The steps are the same on every other look.
                let filmed = [
                    Material::PitchObsidian,
                    Material::DarkLiquidGlass,
                    Material::LightLiquidGlass,
                ];
                book.films = scale == 1. && filmed.contains(&material);
                desk.dress(style, material, scale);
                desk.docks(&mut book);
                desk.notches(&mut book);
                desk.menus(&mut book);
                desk.search(&mut book);
                let r = &desk.app.renderer;
                side::pixels(r, (style, material, scale), &mut book);
                widgets::pixels(r, (style, material, scale), &mut book)
            }
        }
    }
    book.close();
    drop(desk);
    unsafe { CoUninitialize() }
}
