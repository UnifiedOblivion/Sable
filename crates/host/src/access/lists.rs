//! What is on each surface, as a list. Every place comes from the surface's
//! own hit test or from the geometry that hit test reads, and every word is
//! one the surface shows, so the list follows whatever the surface becomes.
use super::{
    scan::{spots, Spot},
    *,
};
use ::files::{
    glance::{self, Glance},
    preview::Press,
};
use platform_win::agents::{Session, Status};

mod notch;
mod search;
pub use notch::notch_list;
pub use search::search_list;

/// A box in a surface's own units: left, top, width and height.
type Box4 = (f32, f32, f32, f32);

/// Where a surface's own units are on screen.
#[derive(Clone, Copy)]
pub struct Frame {
    pub window: RECT,
    pub scale: f32,
}
impl Frame {
    pub fn of(surface: &Surface) -> Self {
        Self {
            window: surface.bounds,
            scale: surface.scale,
        }
    }
    /// The window's size in the surface's own units.
    pub fn area(self) -> (f32, f32) {
        let r = self.window;
        (
            (r.right - r.left) as f32 / self.scale,
            (r.bottom - r.top) as f32 / self.scale,
        )
    }
}
/// A list being made.
pub struct List {
    items: Vec<Element>,
    frame: Frame,
    /// Where the hit test's origin is in the window.
    shift: (f32, f32),
}
/// The same words give the same number, in this list and the next.
fn number(key: &str) -> i32 {
    let hash = key.bytes().fold(0x811c_9dc5_u32, |h, b| {
        (h ^ b as u32).wrapping_mul(0x0100_0193)
    });
    // The surface itself is number 0.
    ((hash & 0x7fff_ffff) as i32).max(1)
}
impl List {
    pub fn new(part: Part, name: &str, frame: Frame) -> Self {
        let mut list = Self {
            items: Vec::with_capacity(32),
            frame,
            shift: (0., 0.),
        };
        list.items.push(Element {
            id: 0,
            parent: 0,
            part,
            name: name.into(),
            help: String::new(),
            keys: String::new(),
            value: None,
            bounds: frame.window,
            point: POINT {
                x: frame.window.left,
                y: frame.window.top,
            },
            what: None,
            enabled: true,
            on: None,
            chosen: None,
            open: None,
            level: None,
            place: None,
        });
        list
    }
    fn pixel(&self, x: f32, y: f32) -> POINT {
        let (b, s) = (self.frame.window, self.frame.scale);
        POINT {
            x: b.left + ((x + self.shift.0) * s).round() as i32,
            y: b.top + ((y + self.shift.1) * s).round() as i32,
        }
    }
    fn add(
        &mut self,
        parent: usize,
        part: Part,
        key: &str,
        name: String,
        at: Box4,
    ) -> &mut Element {
        let (from, to) = (self.pixel(at.0, at.1), self.pixel(at.0 + at.2, at.1 + at.3));
        let point = self.pixel(at.0 + at.2 / 2., at.1 + at.3 / 2.);
        self.items.push(Element {
            id: number(key),
            parent,
            part,
            name,
            bounds: RECT {
                left: from.x,
                top: from.y,
                right: to.x,
                bottom: to.y,
            },
            point,
            help: String::new(),
            keys: String::new(),
            value: None,
            what: None,
            enabled: true,
            on: None,
            chosen: None,
            open: None,
            level: None,
            place: None,
        });
        let last = self.items.len() - 1;
        &mut self.items[last]
    }
    /// Something the hit test answered with. It keeps its number as long as
    /// the answer is the same.
    fn spot<T>(
        &mut self,
        parent: usize,
        part: Part,
        what: What,
        name: String,
        s: &Spot<T>,
    ) -> &mut Element {
        let point = self.pixel(s.point.0, s.point.1);
        let e = self.add(parent, part, &format!("{what:?}"), name, s.rect());
        e.what = Some(what);
        e.point = point;
        e
    }
    /// Words that stand on the surface and do nothing. Nothing is added for
    /// words that are not there.
    fn text(&mut self, parent: usize, key: &str, words: &str, at: Box4) {
        let words = words.trim();
        if !words.is_empty() {
            self.add(parent, Part::Text, key, words.into(), at);
        }
    }
    /// A container by its name, made when the first thing goes into it. It is
    /// as large as what it holds.
    fn group(&mut self, part: Part, name: &str) -> usize {
        let made = self
            .items
            .iter()
            .position(|e| e.part == part && e.what.is_none() && e.parent == 0 && e.name == name);
        made.filter(|i| *i > 0).unwrap_or_else(|| {
            self.add(
                0,
                part,
                &format!("group {name}"),
                name.into(),
                (0., 0., 0., 0.),
            );
            self.items.len() - 1
        })
    }
    fn finish(mut self) -> Tree {
        let mut taken = std::collections::HashSet::from([0]);
        for e in &mut self.items[1..] {
            // Two things of one name are told apart by their order.
            while !taken.insert(e.id) {
                e.id = e.id.checked_add(1).unwrap_or(1)
            }
        }
        for i in (0..self.items.len()).rev() {
            let holds = self.items[i].what.is_none() && !matches!(self.items[i].part, Part::Text);
            let within = self.items[1..]
                .iter()
                .enumerate()
                .filter(|(k, e)| holds && e.parent == i && k + 1 != i)
                .map(|(_, e)| e.bounds)
                .reduce(|a, b| RECT {
                    left: a.left.min(b.left),
                    top: a.top.min(b.top),
                    right: a.right.max(b.right),
                    bottom: a.bottom.max(b.bottom),
                });
            if let Some(bounds) = within {
                self.items[i].bounds = bounds
            }
        }
        Tree {
            items: self.items,
            ..Default::default()
        }
    }
}

/// Words with a comma between them, where there are any.
fn joined<'a>(parts: impl IntoIterator<Item = &'a str>) -> String {
    let mut line = String::new();
    for part in parts.into_iter().map(str::trim).filter(|p| !p.is_empty()) {
        if !line.is_empty() {
            line.push_str(", ")
        }
        line.push_str(part)
    }
    line
}
/// A state as the Notch's Agents tab names it.
fn agent_state(state: Status) -> &'static str {
    match state {
        Status::Working => "Working",
        Status::Waiting => "Waiting",
        Status::Completed => "Done",
        Status::Error => "Failed",
    }
}
/// What an agent is called: its task, or the project it works in.
pub fn agent_name(s: &Session) -> &str {
    if s.title.is_empty() {
        &s.project
    } else {
        &s.title
    }
}
/// The percentage a value reads, if it is one.
fn percent(value: &str) -> Option<f64> {
    value.strip_suffix('%')?.trim().parse().ok()
}

/// What a surface shows that it does not keep itself.
#[derive(Default)]
pub struct Around {
    /// The time and the date in words.
    pub clock: String,
    pub weather: String,
    /// What the other instruments on the Dock say.
    pub said: Vec<(WidgetKind, String)>,
    /// The app in front, by its id.
    pub front: Option<String>,
    /// The shortcuts of the Dock's tools, by their place in `dock::NAMES`.
    pub keys: [String; 4],
}

pub fn dock_list(d: &Dock, frame: Frame, around: &Around) -> Tree {
    let mut list = List::new(Part::Toolbar, "Dock", frame);
    let tools = d.suite_count();
    let instruments = instruments(d);
    // The clock and the weather are on the side the user chose.
    let leading = instruments
        .first()
        .zip(d.tile_rect(0))
        .is_some_and(|(s, tile)| s.left < tile.0);
    if leading {
        add_instruments(&mut list, &instruments, around)
    }
    for i in 0..tools + d.apps.len() {
        let Some(at) = d.tile_rect(i) else { continue };
        let what = What::Tile(i);
        if let Some(slot) = d.suite_slot_at(i).filter(|_| i < tools) {
            let group = list.group(Part::Group, "Tools");
            let name = dock::NAMES[slot];
            let e = list.add(group, Part::Button, name, name.into(), at);
            e.keys = around.keys[slot].clone();
            e.what = Some(what);
            continue;
        }
        let tile = &d.apps[i - tools];
        let group = list.group(Part::Group, "Apps");
        if tile.spacer() {
            list.add(group, Part::Separator, &tile.id, String::new(), at);
            continue;
        }
        let part = if tile.id == dock::VOLUME {
            Part::Slider
        } else {
            Part::Button
        };
        let e = list.add(
            group,
            part,
            &format!("app {}", tile.id),
            tile.name.clone(),
            at,
        );
        e.what = Some(what);
        if tile.id == dock::VOLUME {
            // Pressed, it silences the sound. The keys turn it up and down.
            e.on = Some(tile.on);
            e.level = Some(Level {
                now: (tile.level as f64 * 100.).round(),
                most: 100.,
                step: 2.,
            });
        } else {
            e.name = tile_name(d, tile, around.front.as_deref() == Some(tile.id.as_str()))
        }
    }
    if !leading {
        add_instruments(&mut list, &instruments, around)
    }
    list.finish()
}
/// An app's name and what its tile shows by a mark, a light or a bar.
fn tile_name(d: &Dock, tile: &dock::Tile, front: bool) -> String {
    let windows = match tile.windows {
        0 => String::new(),
        1 => "1 window open".into(),
        n => format!("{n} windows open"),
    };
    let badge = match d.tile_badge(tile) {
        Some(Status::Working) => "agent working",
        Some(Status::Waiting) => "agent waiting for you",
        Some(Status::Completed) => "agent done",
        Some(Status::Error) => "agent failed",
        None => "",
    };
    let front = if front {
        "in front"
    } else if tile.asks {
        "needs you"
    } else {
        ""
    };
    joined([tile.name.as_str(), windows.as_str(), front, badge])
}
/// The clock, the weather and the others beside them. The Dock's hit test
/// finds them by the distance along it alone.
fn instruments(d: &Dock) -> Vec<Spot<WidgetKind>> {
    let top = d.layout().top;
    let mut found = spots((dock::WIDTH, 1.), (4., 2.), |x, _| d.utility_at(x));
    for s in &mut found {
        (s.top, s.bottom) = (top, dock::FLOOR);
        s.point = s.middle()
    }
    found
}
fn add_instruments(list: &mut List, found: &[Spot<WidgetKind>], around: &Around) {
    for s in found {
        let name = match s.what {
            WidgetKind::Clock => around.clock.clone(),
            WidgetKind::Weather => joined(["Weather", around.weather.as_str()]),
            kind => {
                let said = around.said.iter().find(|(k, _)| *k == kind);
                joined([kind.label(), said.map_or("", |(_, words)| words)])
            }
        };
        let group = list.group(Part::Group, "Widgets");
        list.spot(group, Part::Button, What::Instrument(s.what), name, s);
    }
}

pub fn side_list(n: &side::Side, frame: Frame) -> Tree {
    use side::{Hit, VIEWS};
    let mut list = List::new(Part::Pane, "Side Notch", frame);
    let (x, y, w, _, _) = n.shape();
    if let Some(a) = &n.approval {
        list.text(0, "request", &a.words, (x, y + 52., w, a.height()));
    }
    let views = SideView::ALL;
    let mut words = false;
    for s in spots(n.area(), (6., 6.), |x, y| n.hit(x, y)) {
        let what = What::Side(s.what);
        let row = matches!(s.what, Hit::Row(_) | Hit::Act | Hit::Write | Hit::Foot);
        if row && !std::mem::replace(&mut words, true) {
            // What the view says stands between its tabs and its rows.
            let at = (x, y, w, 38.);
            list.text(0, "heading", n.page_heading(), at);
            if let Some(blank) = n.blank() {
                list.text(0, "empty", &joined([blank.title, blank.line]), at)
            }
        }
        match s.what {
            Hit::Tab => {
                let name = joined(["Side Notch", side_summary(n).as_str()]);
                list.spot(0, Part::Button, what, name, &s).open = Some(false)
            }
            Hit::View(view) => {
                let i = views.iter().position(|v| *v == view).unwrap_or(0);
                let tabs = list.group(Part::Tabs, "Views");
                let e = list.spot(tabs, Part::Tab, what, VIEWS[i].into(), &s);
                e.chosen = Some(n.view == view);
                e.place = Some((i as i32 + 1, views.len() as i32))
            }
            Hit::Row(i) => {
                let Some([title, state, detail]) = n.row_words(i) else {
                    continue;
                };
                let rows = list.group(Part::List, VIEWS[n.view as usize]);
                let name = joined([title.as_str(), state.as_str()]);
                let e = list.spot(rows, Part::ListItem, what, name, &s);
                e.help = detail;
                e.place = Some((i as i32 + 1, n.listed() as i32));
                // A countdown's only action is to end it.
                if matches!(
                    n.items.get(i).filter(|_| n.view == SideView::Live),
                    Some(item) if matches!(item.target, side::Target::Timer(..))
                ) {
                    e.help = joined([e.help.as_str(), "Press to stop"])
                }
            }
            Hit::Review(action) => {
                let Some(a) = &n.approval else { continue };
                let e = list.spot(0, Part::Button, what, action.name().into(), &s);
                e.id = number(&format!("review {:?} {action:?}", a.session.request()));
                e.enabled = a.enabled(action);
                e.help = a.words.clone();
            }
            Hit::Decide(i, yes) => {
                let title = n.items.get(i).map_or("", |i| &i.title);
                let rows = list.group(Part::List, VIEWS[n.view as usize]);
                let word = if yes { "Approve" } else { "Deny" };
                let name = joined([word, title]);
                list.spot(rows, Part::Button, what, name, &s);
            }
            Hit::Choose(i, k) => {
                let Some(item) = n.items.get(i) else { continue };
                let choices = &item.choices;
                let word = choices.words.get(usize::from(k));
                let rows = list.group(Part::List, VIEWS[n.view as usize]);
                let name = joined([word.map_or("", String::as_str), &item.title]);
                let e = list.spot(rows, Part::Button, what, name, &s);
                if k == 0 && choices.lead == Some(1) {
                    e.help = "Selected if you don’t respond".into()
                }
            }
            Hit::Act => {
                // In the field of Ask it is the voice.
                let act = n.blank().and_then(|b| b.act);
                let name = act.map_or("Ask by voice", |a| a.1).into();
                list.spot(0, Part::Button, what, name, &s);
            }
            Hit::Write => {
                let e = list.spot(0, Part::Edit, what, n.write_hint().into(), &s);
                e.value = Some(n.typed().into())
            }
            Hit::Send => {
                let ask = n.view == SideView::Ask;
                let name = if ask { "Ask" } else { "Save note" };
                list.spot(0, Part::Button, what, name.into(), &s);
            }
            Hit::Start(minutes) => {
                let name = format!("Start a timer, {minutes} minutes");
                list.spot(0, Part::Button, what, name, &s);
            }
            Hit::Halt => {
                let left = n.clock_left().unwrap_or_default();
                let name = joined(["Stop the timer", left.as_str()]);
                list.spot(0, Part::Button, what, name, &s);
            }
            Hit::Foot => {
                let name = n.footer().into();
                list.spot(0, Part::Button, what, name, &s);
            }
            Hit::Previous => {
                list.spot(0, Part::Button, what, "Previous page".into(), &s);
            }
            Hit::Next => {
                list.spot(0, Part::Button, what, "Next page".into(), &s);
            }
            Hit::Pin => {
                list.spot(0, Part::Button, what, "Keep open".into(), &s).on = Some(n.pinned)
            }
            Hit::Panel => {}
        }
    }
    list.finish()
}
/// What the closed tab shows by its lights.
fn side_summary(n: &side::Side) -> String {
    let count = |tone| {
        let rows = n.items.iter().filter(|i| i.tone == tone).count();
        if tone == side::Tone::Working {
            rows + n
                .items
                .iter()
                .flat_map(|i| &i.kids)
                .filter(|k| k.tone == tone)
                .count()
        } else {
            rows
        }
    };
    let mut line = String::new();
    for (tone, word) in [
        (side::Tone::Waiting, "waiting for you"),
        (side::Tone::Failed, "failed"),
        (side::Tone::Working, "working"),
        (side::Tone::Done, "done"),
        (side::Tone::Timer, "timers running"),
    ] {
        let n = count(tone);
        let word = match (tone, n) {
            (side::Tone::Timer, 1) => "timer running",
            _ => word,
        };
        if n > 0 {
            line = joined([line.as_str(), format!("{n} {word}").as_str()])
        }
    }
    line
}

/// The rows of a menu. `hit` is the one the pointer is tested with.
fn add_rows(
    list: &mut List,
    m: &menu::Menu,
    area: (f32, f32),
    what: fn(usize) -> What,
    hit: impl Fn(f32, f32) -> Option<usize>,
) {
    for s in spots(area, (24., 8.), hit) {
        let Some((name, keys)) = m.row_words(s.what) else {
            continue;
        };
        let (name, keys) = (name.to_owned(), keys.to_owned());
        let row = &m.rows[s.what];
        let e = list.spot(0, Part::MenuItem, what(s.what), name, &s);
        e.keys = keys;
        e.on = row.mark();
        e.open = row.opens().then_some(false);
        e.place = Some((s.what as i32 + 1, m.rows.len() as i32));
    }
}
pub fn menu_list(m: &menu::Menu, frame: Frame) -> Tree {
    let mut list = List::new(Part::Menu, "Menu", frame);
    add_rows(&mut list, m, frame.area(), What::Menu, |x, y| m.hit(x, y));
    let mut tree = list.finish();
    let at = What::Menu(m.selected);
    tree.focus = tree.items.iter().find(|e| e.what == Some(at)).map(|e| e.id);
    tree
}
/// A card above the Dock or a widget on the desktop: what it says, and what
/// a click on it does. `at` is where its sheet is in the window.
pub fn widget_list(widget: &widgets::Widget, (x, y): (f32, f32), frame: Frame) -> Tree {
    let mut list = List::new(Part::Pane, widget.kind.label(), frame);
    list.text(0, "says", &widget.value(), (x, y, widget.at.w, widget.at.h));
    let press = |a: f32, b: f32| widget.hit(a - x, b - y).filter(|a| a.presses());
    for s in spots(frame.area(), (8., 8.), press) {
        let name = widget.called(s.what);
        list.spot(0, Part::Button, What::Widget(s.what), name, &s);
    }
    list.finish()
}
/// What came last into a folder, above its tile, or the one of its files that
/// is looked at.
pub fn folder_list(card: &Glance, frame: Frame) -> Tree {
    use glance::Spot::*;
    let mut list = List::new(Part::List, &card.name, frame);
    let mut spots = card.spots();
    // The card has first what lies on top of something else.
    spots.sort_by_key(|(spot, at)| match spot {
        File(i) | Eye(i) => (*i, matches!(spot, Eye(_)) as i32),
        Body => (0, 0),
        In(_) => (1, at.y as i32),
        Back | Open => (2, at.x as i32),
        Whole => (usize::MAX, 0),
    });
    let place = |i: usize| Some((i as i32 + 1, card.len() as i32));
    if let Some(says) = card.says() {
        let (w, h) = frame.area();
        list.text(0, "says", says, (0., 0., w, h / 2.))
    }
    for (spot, r) in spots {
        let at = (r.x, r.y, r.w, r.h);
        let what = Some(What::Preview(window_preview::Spot::Folder(spot)));
        let e = match spot {
            File(i) | Eye(i) => {
                let Some((name, said)) = card.spoken(i) else {
                    continue;
                };
                // The keyboard stays with a file when others come.
                let whose = card.file(i).map_or("".into(), |f| f.0.to_string_lossy());
                if spot == Eye(i) {
                    let key = format!("look {whose}");
                    list.add(0, Part::Button, &key, glance::look_at(&name), at)
                } else {
                    let e = list.add(0, Part::ListItem, &format!("file {whose}"), name, at);
                    (e.help, e.place) = (said, place(i));
                    e.chosen = Some(card.over == Some(spot));
                    e
                }
            }
            Whole => {
                let name = glance::open(&card.name);
                let e = list.add(0, Part::Button, "whole", name, at);
                e.help = card.count().into();
                e
            }
            Body => {
                let (name, reads) = card.look_spoken().unwrap_or_default();
                let e = list.add(0, Part::ListItem, "body", name, at);
                (e.value, e.place) = (reads, card.looks_at().and_then(place));
                e.chosen = Some(true);
                // Something to press may be in the middle of it.
                e.point.y = e.bounds.top + 4;
                e
            }
            In(Press::Fetch) => list.add(0, Part::Button, "fetch", card.button().into(), at),
            In(p @ (Press::Out | Press::Member(_))) => list.add(
                0,
                Part::Button,
                &format!("zip {p:?}"),
                card.preview_name(p),
                at,
            ),
            In(_) => continue,
            Back => list.add(0, Part::Button, "back", glance::BACK.into(), at),
            Open => list.add(0, Part::Button, "open", glance::OPEN.into(), at),
        };
        e.what = what
    }
    let mut tree = list.finish();
    tree.focus = card.over.and_then(|spot| {
        let at = Some(What::Preview(window_preview::Spot::Folder(spot)));
        tree.items.iter().find(|e| e.what == at).map(|e| e.id)
    });
    tree
}
/// The windows of an app, above its tile.
pub fn preview_list(card: &window_preview::Card, frame: Frame) -> Tree {
    use window_preview::Spot::{Close, Tile};
    let mut list = List::new(Part::List, &card.name, frame);
    for s in spots(frame.area(), (8., 8.), |x, y| card.hit(x, y)) {
        let (Tile(i) | Close(i)) = s.what else {
            continue;
        };
        let facts = &card.tiles[i].facts;
        let title = if facts.title.is_empty() {
            &card.name
        } else {
            &facts.title
        };
        let what = What::Preview(s.what);
        if s.what == Close(i) {
            list.spot(0, Part::Button, what, format!("Close {title}"), &s);
            continue;
        }
        let e = list.spot(0, Part::ListItem, what, title.clone(), &s);
        if facts.minimized {
            e.help = "Minimized".into()
        } else if card.tiles[i].front {
            e.help = "In front".into()
        }
        e.chosen = Some(card.hover == Some(s.what));
        e.place = Some((i as i32 + 1, card.tiles.len() as i32));
    }
    let mut tree = list.finish();
    tree.focus = card.hover.and_then(|spot| {
        let at = Some(What::Preview(spot));
        tree.items.iter().find(|e| e.what == at).map(|e| e.id)
    });
    tree
}
/// The tools under a capture. Their places are screen pixels already.
pub fn capture_list(
    bar: Option<&capture::overlay::Bar>,
    keyed: Option<capture::Act>,
    window: RECT,
) -> Tree {
    let frame = Frame { window, scale: 1. };
    let mut list = List::new(Part::Pane, "Capture", frame);
    // The list's own origin is the window's corner, and the bar's is the
    // desktop's.
    list.shift = (-window.left as f32, -window.top as f32);
    let Some(bar) = bar else {
        let help = "Drag to choose a region, or press Tab for a window and Enter to capture it";
        let size = (
            (window.right - window.left) as f32,
            (window.bottom - window.top) as f32,
        );
        let at = (window.left as f32, window.top as f32, size.0, size.1);
        list.text(0, "help", help, at);
        return list.finish();
    };
    let r = &bar.region;
    let at = (r.l as f32, r.t as f32, r.w() as f32, r.h() as f32);
    let size = format!("Region, {} by {}", r.w(), r.h());
    let e = list.add(0, Part::Text, "region", size, at);
    e.help = "Shift and arrows resize it. Alt and arrows move it.".into();
    let tools = list.group(Part::Toolbar, "Capture tools");
    for (act, r) in bar.buttons.iter().filter(|b| b.1.w() > 0) {
        let at = (r.l as f32, r.t as f32, r.w() as f32, r.h() as f32);
        let e = list.add(tools, Part::Button, act.label(), act.label().into(), at);
        e.keys = act.key().into();
        e.what = Some(What::Capture(*act))
    }
    let mut tree = list.finish();
    let at = keyed.map(What::Capture);
    tree.focus = tree
        .items
        .iter()
        .find(|e| at.is_some() && e.what == at)
        .map(|e| e.id);
    tree
}

impl App {
    /// What is on one of the shell's windows. A window that is not on screen
    /// has nothing on it.
    pub(super) fn list_of(&self, hwnd: HWND) -> Tree {
        if let Some((window, scale, rows)) = self.switcher.rows(hwnd) {
            let mut list = List::new(Part::List, "Window switcher", Frame { window, scale });
            let mut focus = None;
            for row in rows {
                let what = What::Switcher(row.position);
                let r = row.hit;
                let e = list.add(
                    0,
                    Part::ListItem,
                    &format!("{what:?}"),
                    row.label,
                    (r.x, r.y, r.w, r.h),
                );
                e.what = Some(what);
                e.chosen = Some(row.selected);
                e.place = Some((row.position as i32 + 1, row.total as i32));
                if row.minimized {
                    e.help = "Minimized".into();
                }
                if row.selected {
                    focus = Some(e.id);
                }
            }
            let mut tree = list.finish();
            tree.focus = focus;
            return tree;
        }
        if self.previews.hwnd() == Some(hwnd) {
            if let Some((card, window, scale)) = self.previews.card() {
                return preview_list(card, Frame { window, scale });
            }
            if let Some((card, window, scale)) = self.previews.glance() {
                return folder_list(card, Frame { window, scale });
            }
        }
        if capture::overlay::hwnd() == Some(hwnd) {
            let mut window = RECT::default();
            unsafe {
                let _ = GetWindowRect(hwnd, &mut window);
            }
            use capture::overlay::{bar, keyed};
            return capture_list(bar().as_ref(), keyed(), window);
        }
        if let Some((widget, window, scale)) = self.desk.shown(hwnd) {
            let pad = widgets::desk::PAD;
            return widget_list(widget, (pad, pad), Frame { window, scale });
        }
        match self.role(hwnd) {
            Some(Role::Dock(s)) if self.screens[s].dock_visible() => dock_list(
                self.screens[s].dock(),
                Frame::of(self.screens[s].dock_surface()),
                &self.around(),
            ),
            Some(Role::Notch(s)) if self.screens[s].notch_visible() => notch_list(
                self.screens[s].island(),
                Frame::of(self.screens[s].notch_surface()),
            ),
            Some(Role::Side) if self.side.shown => {
                side_list(&self.side_notch, Frame::of(&self.side))
            }
            Some(Role::Search) if self.visible => {
                search_list(&self.bar, Frame::of(&self.search), self.access.in_results)
            }
            Some(Role::Menu) => {
                let frame = Frame::of(&self.menu);
                match (&self.popup, &self.card) {
                    (Some(m), _) => menu_list(m, frame),
                    (None, Some(card)) => widget_list(&card.widget, (card.x, card.y), frame),
                    _ => List::new(Part::Pane, "Sable", frame).finish(),
                }
            }
            _ => List::new(
                Part::Pane,
                "Sable",
                Frame {
                    window: RECT::default(),
                    scale: 1.,
                },
            )
            .finish(),
        }
    }
    fn around(&self) -> Around {
        let p = &self.bar.prefs;
        // With the keyboard on the Dock, the app in front is the one the
        // keyboard came from.
        let front = match &self.access.keys {
            Some(keys) => keys.back(),
            None => unsafe { GetForegroundWindow() },
        }
        .0 as usize;
        let app = self
            .bar
            .inventory
            .apps
            .iter()
            .find(|a| a.windows.iter().any(|w| w.0 == front));
        let weather = self.weather.reading.as_ref().map(|r| {
            let sky = widgets::weather_face::condition(r.sky);
            joined([sky, format_temp(r.c, p.temperature_unit).as_str()])
        });
        Around {
            clock: joined([
                self.clock.as_str(),
                native::date(p.measurement_system).as_str(),
            ]),
            weather: weather.unwrap_or_default(),
            said: p
                .dock_instruments()
                .filter(|k| !matches!(k, WidgetKind::Clock | WidgetKind::Weather))
                .map(|k| (k, self.instrument_words(k)))
                .collect(),
            front: app.map(|a| a.id.clone()),
            keys: [
                self.voice_keys[0].clone(),
                self.capture_keys[0].clone(),
                self.hotkey.clone(),
                String::new(),
            ],
        }
    }
}
