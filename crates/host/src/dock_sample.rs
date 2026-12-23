//! The Dock in Settings: its layers on one sheet, and where the row stands
//! for a pointer anywhere on it. The page moves the layers, and the Dock's
//! own code has drawn and measured all of them.
//!
//! The pins are the user's. Agents, windows, and what the instruments say
//! beside the time, the weather and the charge are made up.
use super::*;
use crate::notch::sample::{picture_at, PACE};
use crate::widgets::sample::Set;
use dock::{Part, Tile, SHELF};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::sync::Arc;
use window_preview::{Card, Rect};

/// How far apart the pointers are that the row is measured for, and how far
/// past its ends they go. Between two of them it is as good as straight.
const STEP: f32 = 8.;
const PAST: f32 = 48.;
/// Frames of what moves, and how many the light of a launch takes to breathe
/// in and out once.
const FRAMES: usize = 36;
const BREATH: usize = 32;
/// The windows of one app that a sample preview shows at most.
const WINDOWS: [(i32, i32); 3] = [(1600, 1000), (1280, 900), (1000, 1000)];

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Shot {
    pub tiles: Vec<Pin>,
    /// The instruments, each in its face. An order names them, and the look
    /// it is drawn in does not.
    pub widgets: Vec<(WidgetKind, u8)>,
    /// Three agents at work stand in place of the pins.
    pub agents: bool,
    /// The frames of something that moves, and nothing else.
    pub film: Option<Film>,
    /// The windows of this item, as their preview shows them.
    pub card: Option<usize>,
}
impl Shot {
    pub fn wear(&self, p: &mut Preferences) {
        p.dock_widgets = self.widgets.iter().map(|(kind, _)| *kind).collect();
        p.widget_faces.extend(self.widgets.iter().copied())
    }
}
/// An item of the Dock, as the page knows it.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Pin {
    id: String,
    name: String,
    /// A PNG as a data address.
    icon: Option<String>,
    windows: usize,
    kind: ItemKind,
    style: Option<SpacerStyle>,
    open_only: bool,
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub enum Film {
    /// A tool or a widget under the pointer, by its place in the row.
    Tile(usize),
    Cell(WidgetKind),
    Agents,
    Launch,
}

/// How the Dock stands while a layer of it is drawn.
#[derive(Clone, Copy, PartialEq)]
enum Pose {
    Rest,
    /// The pointer is on a tile. It is lit, or has not been lit yet.
    Tile(usize),
    Unlit(usize),
    Cell(WidgetKind),
}
fn stand(d: &mut Dock, pose: Pose) {
    d.hover = None;
    d.update(1., true);
    d.hover = match pose {
        Pose::Rest => return,
        Pose::Tile(i) | Pose::Unlit(i) => Some(d.center(i)),
        Pose::Cell(kind) => Some(d.utility_anchor(kind)),
    };
    d.update(1., true);
    if matches!(pose, Pose::Unlit(_)) {
        d.highlight = Default::default()
    }
}
/// What the place of a layer is measured from.
#[derive(Clone, Copy)]
enum Hold {
    Panel,
    /// The start of the wing.
    Wing,
    /// The point a tile stands on. The layer grows with the tile.
    Foot(usize),
    /// A tile's middle. The layer keeps its size and its height.
    Middle(usize),
    /// A tile's upper right corner.
    Corner(usize),
}
/// Layers that are drawn together, and the box they fill.
struct Lay {
    name: String,
    /// Which of the two Docks it is of, and how that stands.
    of: usize,
    pose: Pose,
    parts: Vec<Part>,
    at: [f32; 4],
    /// Where it is on the sheet.
    on: (f32, f32),
    /// Where the box is from what holds it, and the tile's size then.
    from: [f32; 3],
}
/// Finds each layer a place on the sheet, in rows from the top. Every edge
/// falls on a whole pixel, as it does on the desktop.
struct Sheet<'a, 'b> {
    c: &'a Canvas<'b>,
    skin: Palette,
    frames: usize,
    of: usize,
    next: (f32, f32),
    low: f32,
    lays: Vec<Lay>,
}
impl<'a, 'b> Sheet<'a, 'b> {
    fn new(c: &'a Canvas<'b>, skin: Palette, frames: usize) -> Self {
        Self {
            c,
            skin,
            frames,
            of: 0,
            next: (0., 0.),
            low: 0.,
            lays: vec![],
        }
    }
    /// Take in layers of the Dock as it stands now. What draws nothing is
    /// left out.
    fn add(&mut self, d: &Dock, name: String, pose: Pose, parts: &[Part], hold: Hold) {
        let each = parts.iter().copied();
        let boxes = each.filter_map(|part| d.part_box(self.c, self.skin, part));
        let whole = boxes.reduce(|a, b| {
            let (x, y) = (a[0].min(b[0]), a[1].min(b[1]));
            let (right, foot) = (
                (a[0] + a[2]).max(b[0] + b[2]),
                (a[1] + a[3]).max(b[1] + b[3]),
            );
            [x, y, right - x, foot - y]
        });
        if let Some(whole) = whole {
            self.lay(d, name, pose, (parts, whole), hold)
        }
    }
    fn lay(
        &mut self,
        d: &Dock,
        name: String,
        pose: Pose,
        (parts, [x, y, w, h]): (&[Part], [f32; 4]),
        hold: Hold,
    ) {
        let px = self.c.px;
        let (left, top) = ((x / px).floor() * px, (y / px).floor() * px);
        let w = ((x + w - left) / px).ceil() * px;
        let h = ((y + h - top) / px).ceil() * px;
        if self.next.0 + w > dock::WIDTH {
            self.next = (0., self.low)
        }
        let on = self.next;
        // A pixel stays free round each, so none is seen in another.
        self.next.0 += w + px;
        self.low = self.low.max(on.1 + h * self.frames as f32 + px);
        let l = d.layout();
        let tile = |i| l.slots.iter().find(|s| s.index == i).copied();
        let (x, y, size) = match hold {
            Hold::Panel => (0., 0., 0.),
            Hold::Wing => (wing(d), 0., 0.),
            Hold::Foot(i) => tile(i).map_or((0., 0., 0.), |s| (s.x, s.y + s.size, s.size)),
            Hold::Middle(i) => (tile(i).map_or(0., |s| s.x), 0., 0.),
            Hold::Corner(i) => tile(i).map_or((0., 0., 0.), |s| (s.x + s.size / 2., s.y, 0.)),
        };
        self.lays.push(Lay {
            name,
            of: self.of,
            pose,
            parts: parts.to_vec(),
            at: [left, top, w, h],
            on,
            from: [left - x, top - y, size],
        })
    }
}
/// The left edge of the wing.
fn wing(d: &Dock) -> f32 {
    let l = d.layout();
    if d.prefs.clock_position == ClockPosition::Left {
        l.left
    } else {
        l.divider
    }
}
/// Thousandths are finer than any pixel.
fn short(v: f32) -> f32 {
    (v * 1000.).round() / 1000.
}

/// Three agents: one is done, one is at work, and one waits for its user.
fn agents(r: &Renderer) -> (Vec<Tile>, Vec<AgentSession>) {
    use AgentStatus::*;
    let all = [
        ("T3 Code", Brand::T3Code, AgentHost::T3Code, Completed),
        ("Cursor", Brand::Cursor, AgentHost::DesktopApp, Working),
        ("Orca", Brand::Orca, AgentHost::Orca, Waiting),
    ];
    let made = all.map(|(name, brand, host, state)| {
        let icon = r.snapshot(64., 64., 2., |c| c.brand(brand, 0., 0., 64.));
        let tile = Tile {
            id: name.into(),
            name: name.into(),
            icon: icon.ok().map(Arc::new),
            windows: 1,
            ..Default::default()
        };
        let session = AgentSession {
            host,
            harness: AgentHarness::Cursor,
            state,
            updated_at: platform_win::agents::seconds(),
            ..Default::default()
        };
        (tile, session)
    });
    made.into_iter().unzip()
}
fn tiles(r: &Renderer, shot: &Shot) -> (Vec<Tile>, Vec<AgentSession>) {
    if shot.agents {
        return agents(r);
    }
    let tile = |pin: &Pin| Tile {
        open_only: pin.open_only,
        id: pin.id.clone(),
        name: pin.name.clone(),
        icon: pin.icon.as_deref().and_then(picture_at).map(Arc::new),
        windows: pin.windows,
        kind: pin.kind,
        style: pin.style.unwrap_or_default(),
        level: 0.64,
        on: true,
        ..Default::default()
    };
    (shot.tiles.iter().map(tile).collect(), vec![])
}
fn set_up(set: &Set, hue: u32, (mut tiles, sessions): (Vec<Tile>, Vec<AgentSession>)) -> Dock {
    let p = &set.prefs;
    let mut d = Dock::default();
    d.restyle(p);
    d.accent = hue;
    d.short_date = native::date_text(&set.now);
    let reading = set.weather.as_ref();
    d.weather = reading.map(|w| (w.sky, format_temp(w.c, p.temperature_unit)));
    instruments::dress(&mut d, &set.sources());
    d.agent_now = platform_win::agents::seconds();
    d.agents = sessions.into();
    // The first app that runs is the one in use.
    if let Some(tile) = tiles.iter_mut().find(|t| t.windows > 0) {
        tile.front = true
    }
    d.set_apps(tiles);
    d.update(1., true);
    d
}
/// Two apps, one that does not run and one in use: what a launch goes from,
/// and what it comes to.
fn pair(set: &Set, hue: u32) -> Dock {
    let app = |id: &str, windows| Tile {
        id: id.into(),
        windows,
        ..Default::default()
    };
    set_up(set, hue, (vec![app("off", 0), app("on", 1)], vec![]))
}
fn click(d: &mut Dock, i: usize) {
    stand(d, Pose::Rest);
    let (x, y) = (d.center(i), SHELF - 20.);
    d.start(x, y);
    d.finish(x, y);
    d.cancel()
}
/// What a click does to a tile, sixty times a second until it is over: how
/// high it hops, and how far it gives.
fn hop(d: &mut Dock, i: usize) -> Vec<[f32; 2]> {
    click(d, i);
    let mut all: Vec<_> = (0..180)
        .map(|_| {
            d.update(1. / 60., false);
            let s = d.layout().slots[i];
            [short(SHELF - s.y - s.size), short(d.press[i].x)]
        })
        .collect();
    let over = all.iter().rposition(|at| *at != [0., 0.]);
    all.truncate(over.map_or(0, |last| last + 1));
    all
}
/// The panel's left edge, the line before the wing and the right edge. Then
/// the middle, the top edge and the size of each tile.
fn row(d: &Dock) -> Vec<f32> {
    let l = d.layout();
    let tiles = l.slots.iter().flat_map(|s| [s.x, s.y, s.size]);
    let edges = [l.left, l.divider, l.right].into_iter();
    edges.chain(tiles).map(short).collect()
}
/// Where everything is, at rest and for a pointer anywhere on the row.
fn measure(d: &mut Dock, pair: &mut Dock, c: &Canvas) -> Value {
    stand(d, Pose::Rest);
    let l = d.layout();
    let m = d.metrics();
    let rest = row(d);
    let tools = d.suite_count();
    let cells: Vec<_> = d.cells().collect();
    let leading = d.prefs.clock_position == ClockPosition::Left;
    // The wave falls while the pointer is on the wing.
    let (mut from, mut to) = (l.left - PAST, l.right + PAST);
    if !cells.is_empty() {
        if leading {
            from = l.divider
        } else {
            to = l.divider
        }
    }
    let count = ((to - from) / STEP) as usize + 1;
    let up: Vec<_> = (0..count)
        .map(|k| {
            d.hover = Some(from + (k as f32 + 0.5) * (to - from) / count as f32);
            d.update(1., true);
            row(d)
        })
        .collect();
    let mut label = 0.;
    let tiles: Vec<_> = (0..tools + d.apps.len())
        .map(|i| {
            let tile = i.checked_sub(tools).map(|j| d.apps[j].clone());
            if tile.as_ref().is_some_and(Tile::spacer) {
                return json!({});
            }
            stand(d, Pose::Tile(i));
            let (wide, top) = d.label_size(c);
            label = top;
            json!({
                "wide":short(wide),"tool":tile.is_none(),
                "windows":tile.as_ref().map_or(0, |t| t.windows),
                // Dictate and the widgets go on moving under the pointer.
                "loops":d.suite_slot_at(i) == Some(0)
                    || tile.as_ref().is_some_and(|t| t.kind == ItemKind::Widget),
                "hops":tile.is_some_and(|t| t.kind != ItemKind::Widget)
            })
        })
        .collect();
    json!({
        "gap":short(m.gap),"top":l.top,"leading":leading,
        "rest":rest,"from":short(from + (to - from) / count as f32 / 2.),
        "step":(to - from) / count as f32,"up":up,
        "tiles":tiles,"cells":cells,"label":label,
        "launch":hop(pair, tools),"switch":hop(pair, tools + 1)
    })
}
/// Every layer the page moves on its own.
fn layers(d: &mut Dock, sheet: &mut Sheet) {
    let tools = d.suite_count();
    let count = tools + d.apps.len();
    let spacer = |d: &Dock, i: usize| i >= tools && d.apps[i - tools].spacer();
    stand(d, Pose::Rest);
    let rest = Pose::Rest;
    // The row at rest is one picture. Only the badges may move on it.
    let each = (0..count).flat_map(|i| [Part::Shadow(i), Part::Icon(i), Part::Mark(i)]);
    let all: Vec<_> = [Part::Shelf, Part::Wing].into_iter().chain(each).collect();
    sheet.add(d, "row".into(), rest, &all, Hold::Panel);
    sheet.add(d, "shelf".into(), rest, &[Part::Shelf], Hold::Panel);
    sheet.add(d, "wing".into(), rest, &[Part::Wing], Hold::Wing);
    for i in tools..count {
        if spacer(d, i) {
            let name = format!("icon{i}");
            sheet.add(d, name, rest, &[Part::Icon(i)], Hold::Middle(i));
            continue;
        }
        let name = |part| format!("{part}{i}");
        sheet.add(d, name("shadow"), rest, &[Part::Shadow(i)], Hold::Foot(i));
        sheet.add(d, name("badge"), rest, &[Part::Badge(i)], Hold::Corner(i));
        sheet.add(d, name("mark"), rest, &[Part::Mark(i)], Hold::Middle(i))
    }
    let named: Vec<_> = (0..count).filter(|i| !spacer(d, *i)).collect();
    for &i in &named {
        let name = |part| format!("{part}{i}");
        // A tool and a widget get a ring from the pointer.
        let rings = i < tools || d.apps[i - tools].kind == ItemKind::Widget;
        if rings {
            let pose = Pose::Unlit(i);
            stand(d, pose);
            sheet.add(d, name("icon"), pose, &[Part::Icon(i)], Hold::Foot(i))
        }
        let pose = Pose::Tile(i);
        stand(d, pose);
        let icon = name(if rings { "lit" } else { "icon" });
        sheet.add(d, icon, pose, &[Part::Icon(i)], Hold::Foot(i));
        sheet.add(d, name("shelf"), pose, &[Part::Shelf], Hold::Panel);
        sheet.add(d, name("hot"), pose, &[Part::Mark(i)], Hold::Middle(i));
        sheet.add(d, name("name"), pose, &[Part::Name], Hold::Middle(i));
        if i == named[named.len() / 2] {
            // These are the same under every tile.
            sheet.add(d, "glow".into(), pose, &[Part::Glow], Hold::Panel);
            sheet.add(d, "spot".into(), pose, &[Part::Spot], Hold::Panel);
            sheet.add(d, "light".into(), pose, &[Part::Light(i)], Hold::Foot(i))
        }
    }
    for (kind, ..) in d.cells().collect::<Vec<_>>() {
        let pose = Pose::Cell(kind);
        stand(d, pose);
        lay_cell(d, sheet, kind);
        let name = format!("shelf{kind:?}");
        sheet.add(d, name, pose, &[Part::Shelf], Hold::Panel)
    }
}
/// One instrument, as the pointer lights it.
fn lay_cell(d: &Dock, sheet: &mut Sheet, kind: WidgetKind) {
    let l = d.layout();
    if let Some((_, x, w, _)) = d.cells().find(|cell| cell.0 == kind) {
        let at = [wing(d) + x, l.top, w, dock::FLOOR - l.top];
        let parts: (&[Part], _) = (&[Part::Wing], at);
        sheet.lay(d, format!("{kind:?}"), Pose::Cell(kind), parts, Hold::Wing)
    }
}
/// The layers that move, as they stand before the first frame.
fn moving(d: &mut Dock, sheet: &mut Sheet, film: Film) {
    let tools = d.suite_count();
    match film {
        Film::Tile(i) => {
            stand(d, Pose::Tile(i));
            let name = format!("lit{i}");
            sheet.add(d, name, Pose::Tile(i), &[Part::Icon(i)], Hold::Foot(i))
        }
        Film::Cell(kind) => {
            stand(d, Pose::Cell(kind));
            lay_cell(d, sheet, kind)
        }
        Film::Agents => {
            stand(d, Pose::Rest);
            for i in tools..tools + d.apps.len() {
                let (name, part) = (format!("badge{i}"), Part::Badge(i));
                sheet.add(d, name, Pose::Rest, &[part], Hold::Corner(i))
            }
            d.update(1. / PACE, false);
        }
        Film::Launch => {
            click(d, tools);
            // Past the moment in which its light comes up.
            for _ in 0..12 {
                d.update(1. / 60., false);
            }
            let hold = Hold::Middle(tools);
            sheet.add(d, "wait".into(), Pose::Rest, &[Part::Mark(tools)], hold)
        }
    }
}

/// The Dock without its panel, taken apart. The page draws the panel itself.
pub fn picture(
    r: &Renderer,
    set: &Set,
    [(skin, hue), (menus, _)]: [(Palette, u32); 2],
    shot: &Shot,
    scale: f32,
) -> Option<(Image, Value)> {
    let own = tiles(r, shot);
    if let Some(i) = shot.card {
        return windows(r, set, menus, own.0.get(i)?, scale);
    }
    let docks = [set_up(set, hue, own), pair(set, hue)].map(RefCell::new);
    let frames = match shot.film {
        None => 1,
        Some(Film::Launch) => BREATH,
        Some(_) => FRAMES,
    };
    let laid = RefCell::new(None);
    r.snapshot(1., 1., scale, |c| {
        let mut sheet = Sheet::new(c, skin, frames);
        let [d, pair] = [0, 1].map(|i| docks[i].borrow_mut());
        let (mut d, mut pair) = (d, pair);
        let row = match shot.film {
            Some(film) => {
                let of = usize::from(film == Film::Launch);
                sheet.of = of;
                moving([&mut *d, &mut *pair][of], &mut sheet, film);
                Value::Null
            }
            None => {
                layers(&mut d, &mut sheet);
                // What a launch ends with: an app in use.
                sheet.of = 1;
                let i = pair.suite_count() + 1;
                for (name, pose) in [("open", Pose::Rest), ("openhot", Pose::Tile(i))] {
                    stand(&mut pair, pose);
                    let hold = Hold::Middle(i);
                    sheet.add(&pair, name.into(), pose, &[Part::Mark(i)], hold)
                }
                measure(&mut d, &mut pair, c)
            }
        };
        laid.replace(Some((sheet.lays, sheet.low, row)));
    })
    .ok()?;
    let (lays, low, row) = laid.take()?;
    let time = native::clock_text(set.now.wHour, set.now.wMinute, set.prefs.clock_format);
    let image = r.snapshot(dock::WIDTH, low.max(1.), scale, |c| {
        let mut now = None;
        for frame in 0..frames {
            for lay in &lays {
                let dock = &docks[lay.of];
                if shot.film.is_none() && now != Some((lay.of, lay.pose)) {
                    now = Some((lay.of, lay.pose));
                    stand(&mut dock.borrow_mut(), lay.pose)
                }
                let ([x, y, w, h], (to, top)) = (lay.at, lay.on);
                let top = top + h * frame as f32;
                c.clip(to, top, w, h, || {
                    c.local(to - x, top - y, 1., || {
                        for part in &lay.parts {
                            dock.borrow().draw_part(c, skin, &time, *part)
                        }
                    })
                })
            }
            if let (Some(_), Some(lay)) = (shot.film, lays.first()) {
                docks[lay.of].borrow_mut().update(1. / PACE, false);
            }
        }
    });
    let parts: Map<_, _> = lays
        .iter()
        .map(|lay| {
            let [_, _, w, h] = lay.at;
            let [dx, dy, size] = lay.from;
            let all = [lay.on.0, lay.on.1, w, h, dx, dy, size].map(short);
            (lay.name.clone(), json!(all))
        })
        .collect();
    let more = json!({
        "size":[dock::WIDTH, low],"parts":parts,"frames":frames,"row":row
    });
    Some((image.ok()?, more))
}

/// What the windows of any app might look like: one with a list and a text,
/// and one with pictures.
fn window(r: &Renderer, i: usize) -> Option<Image> {
    r.snapshot(320., 200., 1., |c| {
        let (ground, bar) = [(0x1c1f29, 0x252936), (0xf4f5f8, 0xe2e5ec)][i % 2];
        c.fill(0., 0., 320., 200., 0., ground, 1.);
        c.fill(0., 0., 320., 18., 0., bar, 1.);
        if i % 2 == 1 {
            for (i, hue) in [0x8fb8e8, 0xe8b88f, 0x9fcfae, 0xc3a6de, 0xe59aa8, 0xe3cf86]
                .into_iter()
                .enumerate()
            {
                let (x, y) = (14. + (i % 3) as f32 * 99., 32. + (i / 3) as f32 * 80.);
                c.fill(x, y, 92., 58., 5., hue, 1.);
                c.fill(x, y + 65., 58., 5., 2.5, 0x5a6172, 0.5)
            }
            return;
        }
        c.fill(0., 18., 72., 182., 0., 0x14161d, 1.);
        for i in 0..6 {
            let w = 48. - (i * 17 % 20) as f32;
            c.fill(12., 32. + i as f32 * 18., w, 6., 3., 0x7d8cb0, 0.42)
        }
        for i in 0..8 {
            let w = 204. - (i * 37 % 90) as f32;
            c.fill(92., 34. + i as f32 * 19., w, 7., 3., 0x9aa7c6, 0.6)
        }
    })
    .ok()
}
/// The windows of an app, on the card that is hung above its icon.
fn windows(
    r: &Renderer,
    set: &Set,
    skin: Palette,
    tile: &Tile,
    scale: f32,
) -> Option<(Image, Value)> {
    let all = WINDOWS.iter().take(tile.windows.max(1)).enumerate();
    let mut shown: Vec<_> = all
        .map(|(i, size)| {
            let mut window = window_preview::Tile::sample("", *size, false);
            if set.prefs.preview_private {
                window.mask(i)
            }
            window
        })
        .collect();
    shown[0].front = true;
    let edges = set.prefs.preview_size.edges();
    let card = Card::new(tile.name.clone(), tile.icon.clone(), shown, edges, 900.);
    let views = [window(r, 0)?, window(r, 1)?];
    let (w, h) = (card.layout.w, card.layout.h);
    let live = |c: &Canvas, i: usize, Rect { x, y, w, h }: Rect| {
        c.rounded_image(&views[i % 2], x, y, w, h, 7., false)
    };
    let image = r.snapshot(w, h, scale, |c| card.draw_content(c, skin, &live));
    Some((image.ok()?, json!({"size":[w, h]})))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set() -> Set {
        let prefs = Preferences {
            dock_suite: DockSuiteIcons::all(true),
            dock_shape: DockShape::Rectangular,
            dock_widgets: vec![WidgetKind::Weather, WidgetKind::Clock],
            show_weather: true,
            show_clock: true,
            ..Default::default()
        };
        Set::of(
            prefs,
            crate::widgets::sample::moment((2026, 12, 21), (10, 9)),
        )
    }
    fn pin(name: &str, windows: usize) -> Pin {
        Pin {
            id: name.into(),
            name: name.into(),
            windows,
            ..Default::default()
        }
    }
    fn draw(set: &Set, shot: &Shot) -> (Image, Value) {
        let (r, _) = headless(16, 16).unwrap();
        let skin = Palette::for_preferences(set.prefs.look(SurfaceId::Dock), false, &set.prefs, 0);
        picture(
            &r,
            set,
            [(skin, VIOLET), (skin.lifted(), VIOLET)],
            shot,
            1.25,
        )
        .unwrap()
    }
    fn numbers(v: &Value) -> Vec<f32> {
        serde_json::from_value(v.clone()).unwrap()
    }
    /// The page puts the layers in a window of the same measures, and plays
    /// the frames at the pace they were drawn for.
    #[test]
    fn the_page_draws_in_the_same_window() {
        let page = include_str!("../../../ui/src/DockPreview.svelte");
        let (w, h, floor) = (dock::WIDTH, dock::HEIGHT, dock::FLOOR);
        for line in [
            format!("const W = {w}, H = {h}, FLOOR = {floor}\n"),
            format!("const SHELF = {SHELF}\n"),
            format!("const PACE = {PACE}\n"),
        ] {
            assert!(page.contains(&line), "{line}")
        }
    }
    /// The page lays the row out between two measured pointers. That has to
    /// be where the Dock itself puts it, halfway up as well.
    #[test]
    fn the_page_can_follow_the_row_from_what_it_is_told() {
        let set = set();
        let shot = Shot {
            tiles: vec![pin("One", 1), pin("Two", 0), pin("Three", 2)],
            ..Default::default()
        };
        let (_, told) = draw(&set, &shot);
        let told = &told["row"];
        let rest = numbers(&told["rest"]);
        let up: Vec<_> = told["up"].as_array().unwrap().iter().map(numbers).collect();
        let number = |name: &str| told[name].as_f64().unwrap() as f32;
        let (from, step) = (number("from"), number("step"));
        assert_eq!(rest.len(), 3 + 3 * 7);
        let mut d = set_up(
            &set,
            VIOLET,
            (tiles(&headless(16, 16).unwrap().0, &shot).0, vec![]),
        );
        for (x, rise) in [(d.center(2) + 3.3, 1.), (d.center(5) - 11., 0.4)] {
            d.hover = Some(x);
            d.update(1., true);
            // As it is a part of the way up.
            for amount in d.amounts.iter_mut() {
                amount.x *= rise
            }
            d.engage.x = rise;
            let at = (x - from) / step;
            let (k, t) = (at.floor() as usize, at.fract());
            for (i, real) in row(&d).into_iter().enumerate() {
                let high = up[k][i] + (up[k + 1][i] - up[k][i]) * t;
                let laid = rest[i] + (high - rest[i]) * rise;
                assert!((laid - real).abs() < 0.12, "{x} {i}: {laid} {real}")
            }
        }
    }
    #[test]
    fn a_sheet_holds_every_layer_and_only_what_was_asked_for() {
        let set = set();
        let pins = vec![
            pin("One", 1),
            Pin {
                kind: ItemKind::Spacer,
                style: Some(SpacerStyle::Divider),
                ..pin("spacer", 0)
            },
            pin("Two", 0),
        ];
        let shot = Shot {
            tiles: pins.clone(),
            ..Default::default()
        };
        let (image, told) = draw(&set, &shot);
        let parts = told["parts"].as_object().unwrap();
        for name in [
            "row", "wing", "glow", "spot", "light", "icon0", "lit0", "icon4", "mark4", "hot4",
            "name4", "shadow4", "icon5", "icon6", "Weather", "Clock", "open",
        ] {
            assert!(parts.contains_key(name), "{name}")
        }
        // An app has no ring, a spacer has no name, and no agent is at work.
        for name in ["lit4", "name5", "mark5", "badge4", "wait"] {
            assert!(!parts.contains_key(name), "{name}")
        }
        // No two of them share a pixel, and none is off the sheet.
        let px = |v: f32| (v * 1.25).round() as u32;
        let boxes: Vec<_> = parts.values().map(numbers).collect();
        for (i, a) in boxes.iter().enumerate() {
            assert!(px(a[0] + a[2]) <= image.width && px(a[1] + a[3]) <= image.height);
            for b in &boxes[..i] {
                let apart = |k: usize| a[k] + a[k + 2] <= b[k] || b[k] + b[k + 2] <= a[k];
                assert!(apart(0) || apart(1), "{a:?} {b:?}")
            }
        }
        // A hop goes up and comes down again.
        let hop = told["row"]["launch"].as_array().unwrap();
        let high = hop.iter().map(|at| numbers(at)[0]).fold(0., f32::max);
        assert!(high > 8. && hop.len() > 20 && hop.len() < 180, "{high}");

        // The frames of a film are not alike.
        for (film, agents, name) in [
            (Film::Tile(0), false, "lit0"),
            (Film::Cell(WidgetKind::Weather), false, "Weather"),
            (Film::Agents, true, "badge5"),
            (Film::Launch, false, "wait"),
        ] {
            let shot = Shot {
                tiles: pins.clone(),
                agents,
                film: Some(film),
                ..Default::default()
            };
            let (image, told) = draw(&set, &shot);
            let at = numbers(&told["parts"][name]);
            let frame = |k: usize| -> Vec<u8> {
                let (x, w) = (px(at[0]) as usize, px(at[2]) as usize);
                let (y, h) = (
                    px(at[1]) as usize + k * px(at[3]) as usize,
                    px(at[3]) as usize,
                );
                let row = |y: usize| {
                    let from = (y * image.width as usize + x) * 4;
                    image.pixels[from..from + w * 4].to_vec()
                };
                (y..y + h).flat_map(row).collect()
            };
            let count = told["frames"].as_u64().unwrap() as usize;
            assert!(count > 20 && frame(0).iter().any(|p| *p > 0));
            assert_ne!(frame(0), frame(count / 2), "{film:?}")
        }
        // A preview is as wide as the windows on it.
        let card = |windows| {
            let shot = Shot {
                tiles: vec![pin("One", windows)],
                card: Some(0),
                ..Default::default()
            };
            numbers(&draw(&set, &shot).1["size"])[0]
        };
        assert!(card(1) > 240. && card(2) > card(1) + 60.)
    }
}
