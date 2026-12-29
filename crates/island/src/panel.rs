//! The open Notch: its signs, and what each of them opens.
//!
//! The signs stand on the hardware at the leading side, with the settings and
//! the way out opposite. Under them each view has one thing to look at, and
//! the panel is only as tall as what it holds.
use super::*;
use crate::body::{on_hardware, CORNER, HEAD};

/// Left, top, width and height.
pub(super) type Box4 = (f32, f32, f32, f32);
/// Where the content starts, how wide it is, and how far down it begins.
pub(super) const LEFT: f32 = 40.;
pub(super) const WIDE: f32 = 420.;
pub(super) const TOP: f32 = HEAD + 8.;
/// What the content keeps clear of the panel's foot.
pub(super) const UNDER: f32 = 14.;
/// Three columns, and from one to the next.
const COLUMN: f32 = 132.;
const STEP: f32 = 144.;
/// A row of quiet controls, and what parts two rows.
const ROW: f32 = 28.;
const GUTTER: f32 = 10.;

/// Each view: its name, its sign and the room its name takes.
const TABS: [(&str, Glyph, f32); 5] = [
    ("Hub", Glyph::Hub, 32.),
    ("Shelf", Glyph::Shelf, 37.),
    ("Controls", Glyph::Sliders, 56.),
    ("Agents", Glyph::Agents, 49.),
    ("Tray", Glyph::Tray, 32.),
];
pub(super) const VIEWS: usize = TABS.len();
/// Where the signs start, how far apart they are, and the top and height of
/// the lozenge under the chosen one.
const NAV: f32 = 34.;
const SIGN: f32 = 28.;
const SEAT: (f32, f32) = (6., 26.);
const SETTINGS: Box4 = (410., SEAT.0, SIGN, SEAT.1);
const CLOSE: Box4 = (438., SEAT.0, SIGN, SEAT.1);

/// The cover in the full player and in the card beside the favourites.
const COVER: Box4 = (LEFT, TOP, 108., 108.);
const CARD: Box4 = (LEFT, TOP, WIDE, 68.);
const CARD_COVER: f32 = 52.;
/// The full player's rail, by its left edge, width and middle.
const RAIL: (f32, f32, f32) = (164., 296., 107.);
/// Room for a title in the full player and in the card.
pub(super) const TITLES: [f32; 2] = [262., 194.];
/// Tall and small tiles, and the widgets above a row of small ones.
const TALL: f32 = 92.;
const SMALL: f32 = 50.;
const WIDGET: f32 = 84.;
/// A switch in the Controls view.
const PLATE: f32 = 42.;

pub(super) fn within((l, t, w, h): Box4, x: f32, y: f32) -> bool {
    (l..l + w).contains(&x) && (t..t + h).contains(&y)
}
/// Whether a mark at `(u, v)` in a card `h` tall would stand out past one of
/// its round leading corners.
pub(super) fn past_corner((u, v): (f32, f32), h: f32, r: f32) -> bool {
    r > 0. && (r - u).max(0.).hypot((r - v).max(v + r - h).max(0.)) > r - 1.
}
/// What has the Hub: the player on its own, a card of what plays, the user's
/// widgets, or the favourites alone.
#[derive(Clone, Copy, PartialEq)]
enum Lead {
    Player,
    Card,
    Widgets,
    Favourites,
}
/// The row of the Controls view that starts things: name, width and icon.
const COMMANDS: [(&str, f32, usize); 3] = [("Dictate", 78., 0), ("Search", 74., 2), ("", 92., 0)];
/// The two voice settings at the end of that row, by left edge and width.
const VOICE: [(Control, f32, f32); 2] = [
    (Control::VoiceEngine, 306., 70.),
    (Control::VoiceStyle, 378., 82.),
];

impl Island {
    /// The name of a tab, by its place in the bar.
    pub fn tab_name(i: usize) -> &'static str {
        TABS.get(i).map_or("", |t| t.0)
    }
    /// Left edge and width of a sign once the bar has settled.
    pub(super) fn tab_cell(&self, i: usize) -> (f32, f32) {
        let chosen = self.tab.min(VIEWS - 1);
        let before = if i > chosen { TABS[chosen].2 } else { 0. };
        let own = if i == chosen { TABS[chosen].2 } else { 0. };
        (NAV + SIGN * i as f32 + before, SIGN + own)
    }
    /// How tall the panel is for the view it shows.
    pub(super) fn panel_height(&self) -> f32 {
        UNDER
            + match self.tab {
                1 if self.shelf.is_empty() => TOP + 92.,
                1 => {
                    let (_, y, _, h) = Self::cell(self.shelf.len().min(SHELF) - 1);
                    y + h
                }
                2 => self.command_top() + ROW,
                3 => self.agents.foot() + ROW,
                4 => self.tray.foot() + ROW,
                _ => self.quick_top() + ROW,
            }
    }
    fn lead(&self) -> Lead {
        if !self.shortcuts_visible() {
            Lead::Player
        } else if self.strip_visible() {
            Lead::Card
        } else if !self.widgets.is_empty() {
            Lead::Widgets
        } else {
            Lead::Favourites
        }
    }
    /// Where the favourites start in the Hub.
    fn tiles_top(&self) -> f32 {
        TOP + match self.lead() {
            Lead::Card => CARD.3 + GUTTER,
            Lead::Widgets => WIDGET + GUTTER,
            _ => 0.,
        }
    }
    /// The top of the row of quiet instruments, in the Hub and in Controls.
    fn quick_top(&self) -> f32 {
        if self.tab == 2 {
            let rows = self.drawer.len().min(DRAWER).div_ceil(3);
            return TOP + rows as f32 * (PLATE + 8.) + if rows > 0 { 2. } else { 0. };
        }
        let tiles = match self.lead() {
            Lead::Player => return TOP + COVER.3 + GUTTER,
            Lead::Favourites if !self.small_tiles() => TALL,
            Lead::Favourites => 2. * SMALL,
            _ => SMALL,
        };
        self.tiles_top() + tiles + GUTTER
    }
    fn command_top(&self) -> f32 {
        self.quick_top() + ROW + GUTTER
    }
    fn command(&self, i: usize) -> Box4 {
        let left = LEFT + COMMANDS[..i].iter().map(|c| c.1 + 4.).sum::<f32>();
        (left - 6., self.command_top(), COMMANDS[i].1, ROW)
    }
    fn favourites(&self) -> usize {
        self.hub.len().min(FAVOURITES)
    }
    /// A Player tile stands with the favourites where the two take turns.
    fn player_tile(&self) -> bool {
        !self.beside && !self.player.title.is_empty()
    }
    pub(super) fn tile_count(&self) -> usize {
        self.favourites() + usize::from(self.player_tile())
    }
    /// Up to five tiles stand tall in one row. More make two rows of small
    /// tiles, and under a card or widgets there is one row of small ones.
    fn small_tiles(&self) -> bool {
        self.lead() != Lead::Favourites || self.tile_count() > 5
    }
    pub(super) fn shortcut_bounds(&self, slot: usize) -> Box4 {
        let (count, top) = (self.tile_count().max(1), self.tiles_top());
        let row = |here: usize, at: usize, columns: usize, y: f32, h: f32| {
            let step = (WIDE / columns as f32).floor().min(105.);
            let left = LEFT + ((WIDE - step * here as f32) / 2.).floor();
            (left + at as f32 * step + 2., y, step - 4., h)
        };
        if self.lead() != Lead::Favourites {
            return row(count, slot, count, top, SMALL);
        }
        if count > 5 {
            // A shorter second row sits centred under the first.
            let columns = count.div_ceil(2);
            let (down, across) = (slot / columns, slot % columns);
            let here = if down == 0 { columns } else { count - columns };
            return row(here, across, columns, top + SMALL * down as f32, SMALL);
        }
        row(count, slot, count, top, TALL)
    }
    /// Where a widget stands in the Hub: one, two or three to the row.
    fn widget_bounds(&self, i: usize) -> Box4 {
        let n = self.widgets.len().clamp(1, HUB_WIDGETS) as f32;
        let w = (WIDE - 12. * (n - 1.)) / n;
        (LEFT + (w + 12.) * i as f32, TOP, w, WIDGET)
    }
    /// A Shelf cell: left, top, width and height, with the picture above and
    /// its name under it. Four across and two down.
    pub fn cell(i: usize) -> Box4 {
        (
            LEFT + 107. * (i % 4) as f32,
            TOP + 74. * (i / 4) as f32,
            99.,
            PICTURE + 18.,
        )
    }
    /// A switch or a reading of the Controls view.
    fn tile(j: usize) -> Box4 {
        (
            LEFT + STEP * (j % 3) as f32,
            TOP + (PLATE + 8.) * (j / 3) as f32,
            COLUMN,
            PLATE,
        )
    }
    fn quick_cell(&self, i: usize) -> Box4 {
        (LEFT + STEP * i as f32, self.quick_top(), COLUMN, ROW)
    }
    /// The track of a level, by its left edge and width.
    pub(super) fn level_track(i: usize) -> (f32, f32) {
        (LEFT + STEP * i as f32 + 25., 72.)
    }
    /// The full player's keys: previous, play or pause, next.
    fn media_key(&self, i: usize) -> Box4 {
        if self.lead() == Lead::Card {
            (326. + 42. * i as f32, 62., 36., 36.)
        } else {
            (
                RAIL.0 + RAIL.1 / 2. - 17. + 46. * (i as f32 - 1.),
                120.,
                34.,
                34.,
            )
        }
    }
    /// The control behind a quick cell or a switch: slot, name, value.
    pub fn quick(&self, i: usize) -> Option<&(usize, String, String)> {
        if i < 3 {
            self.controls.get(i)
        } else {
            self.drawer.get(i - 3).filter(|_| i - 3 < DRAWER)
        }
    }

    /// What is at a place in the open panel, measured from its own top.
    pub(super) fn panel_control(&self, x: f32, y: f32) -> Option<Control> {
        use Control::*;
        let at = |b: Box4| within(b, x, y);
        if y < HEAD {
            if at(CLOSE) {
                return Some(Close);
            }
            if at(SETTINGS) {
                return Some(Settings);
            }
            return (0..VIEWS)
                .find(|i| {
                    let (l, w) = self.tab_cell(*i);
                    at((l, SEAT.0, w, SEAT.1))
                })
                .map(Tab);
        }
        match self.tab {
            1 => (0..self.shelf.len().min(SHELF))
                .find(|i| at(Self::cell(*i)))
                .map(Item),
            3 => self.agents.control(x, y),
            4 => self.tray.control(x, y),
            2 => (0..self.drawer.len().min(DRAWER))
                .find(|j| at(Self::tile(*j)))
                .map(|j| Quick(3 + j))
                .or_else(|| (0..3).find(|i| at(self.command(*i))).map(Command))
                .or_else(|| self.voice_cell(x, y))
                .or_else(|| self.quick_control(x, y)),
            _ => self.hub_control(x, y).or_else(|| self.quick_control(x, y)),
        }
    }
    fn voice_cell(&self, x: f32, y: f32) -> Option<Control> {
        let top = self.command_top();
        VOICE
            .into_iter()
            .filter(|_| !self.engine_label.is_empty())
            .find(|(_, l, w)| within((*l, top, *w, ROW), x, y))
            .map(|v| v.0)
    }
    fn quick_control(&self, x: f32, y: f32) -> Option<Control> {
        use Control::*;
        for (i, (id, _, _)) in self.controls.iter().take(3).enumerate() {
            let (l, t, w, h) = self.quick_cell(i);
            // The sign opens the control itself. The rest of a level is its
            // slider.
            if self.slides(i, *id) && within((l + 22., t, w - 22., h), x, y) {
                return Some(Level(i));
            }
            if within((l - 4., t, w + 4., h), x, y) {
                return Some(Quick(i));
            }
        }
        within(self.add_cell()?, x, y).then_some(CustomizeStrip)
    }
    /// The way to add a quick control, while there is room for one.
    fn add_cell(&self) -> Option<Box4> {
        let n = self.controls.len();
        let (l, t, w, h) = self.quick_cell(n);
        (n < 3).then_some((l - 4., t, if n == 0 { w + 20. } else { 104. }, h))
    }
    fn slides(&self, i: usize, id: usize) -> bool {
        matches!(id, 3 | 9) && self.shown(i).is_some()
    }
    fn hub_control(&self, x: f32, y: f32) -> Option<Control> {
        use Control::*;
        let lead = self.lead();
        if matches!(lead, Lead::Player | Lead::Card) {
            let key = |i: &usize| self.player.buttons[*i] && within(self.media_key(*i), x, y);
            if let Some(i) = (0..3).find(key) {
                return Some(Media(i));
            }
        }
        match lead {
            Lead::Player => {
                let (l, w, mid) = RAIL;
                if within(BACK, x, y) {
                    return Some(SwitchHub);
                }
                return (self.player.seek && within((l - 5., mid - 11., w + 10., 22.), x, y))
                    .then_some(Scrub);
            }
            Lead::Card if within((CARD.0, CARD.1, 280., CARD.3), x, y) => return Some(SwitchHub),
            Lead::Widgets => {
                let n = self.widgets.len().min(HUB_WIDGETS);
                let hit = (0..n).find(|i| within(self.widget_bounds(*i), x, y));
                if let Some(i) = hit {
                    return Some(Widget(i));
                }
            }
            _ => {}
        }
        let slot = (0..self.tile_count()).find(|i| within(self.shortcut_bounds(*i), x, y))?;
        Some(if slot == self.favourites() {
            SwitchHub
        } else {
            HubShortcut(slot)
        })
    }
    /// Follow the pointer while the rail or a level is held. Returns whether
    /// a held control took the movement.
    pub fn drag(&mut self, x: f32) -> bool {
        match self.pressed {
            Some(Control::Scrub) => self.progress = ((x - RAIL.0) / RAIL.1).clamp(0., 1.),
            Some(Control::Level(i)) => {
                let Some((_, _, value)) = self.controls.get(i) else {
                    return false;
                };
                let (left, width) = Self::level_track(i);
                let v = ((x - left) / width).clamp(0., 1.);
                self.level = Some((i, v, value.clone()))
            }
            _ => return false,
        }
        true
    }
    pub fn clip_at(&self, i: usize, x: f32, y: f32) -> Option<u64> {
        let item = self.shelf.get(i)?;
        let (left, top, w, _) = Self::cell(i);
        let y = y - GAP * self.float.x;
        let width = clip_width(&item.detail);
        (item.tag == "Clip"
            && !item.detail.is_empty()
            && (left + w - width - 6. ..left + w - 4.).contains(&x)
            && (top + PICTURE - 20. ..top + PICTURE - 3.).contains(&y))
        .then_some(item.id)
    }
    /// How far along the track is, in steps too small to see: a third of a
    /// point of the rail, and the second the clock beside it shows.
    pub(super) fn track_step(&self) -> u32 {
        let along = (self.progress * RAIL.1 * 3.) as u32;
        along << 16 | (self.progress * self.player.duration) as u32 & 0xffff
    }

    // ---- Drawing ----

    /// The whole panel, from its own top.
    pub(super) fn draw_panel(&self, c: &Canvas, p: Palette) {
        let _ink = c.pale_scope(p.light);
        let (from, to, t) = self.tabs.views();
        if self.tabs.settled() {
            self.view(c, p, to)
        } else {
            let area = (24., HEAD, 452., 228.);
            let _body = self.inside(c, 0.);
            c.view_change(
                self.change,
                area,
                t,
                |c| self.view(c, p, from),
                |c| self.view(c, p, to),
                self.hue,
                p,
            )
        }
        let (_own, p) = on_hardware(c, p);
        self.nav(c, p)
    }
    fn view(&self, c: &Canvas, p: Palette, tab: usize) {
        match tab {
            1 => self.shelf_view(c, p),
            2 => self.controls_view(c, p),
            3 => self.agent_rows(c, p),
            4 => self.tray_rows(c, p),
            _ => self.hub_view(c, p),
        }
    }
    /// The signs. The chosen one is named, in a lozenge that travels.
    fn nav(&self, c: &Canvas, p: Palette) {
        let (top, tall) = SEAT;
        let mid = top + tall / 2.;
        let pull = if self.calm || self.reduced {
            0.
        } else {
            self.indicator.v
        };
        let seat = Lozenge {
            x: self.indicator.x,
            y: top,
            w: self.indicator_wide.x,
            h: tall,
            r: c.pill(tall),
            press: self.press.amount(Control::Tab(self.tab)),
            pull: (pull, 0.),
        };
        c.lozenge(seat, self.lamp(), p);
        let mut x = NAV;
        for (i, (name, sign, room)) in TABS.into_iter().enumerate() {
            let k = Control::Tab(i);
            let open = self.names[i].x.clamp(0., 1.);
            let wide = SIGN + room * open;
            c.wash(x, top, wide, tall, c.pill(tall), self.heat(k) * (1. - open));
            let ink = mix(DIM, WHITE, open.max(0.7 * self.hover.amount(k)));
            c.glyph(sign, c.snap(x + 6.5), mid - 7.5, 15., ink);
            let named = ((open - 0.45) / 0.55).clamp(0., 1.);
            if named > 0. {
                c.clip(x + SIGN - 3., top, room * open, tall, || {
                    c.fade(named, || {
                        c.text(name, x + SIGN - 2., mid - 0.5, room, 12., 1, WHITE)
                    })
                })
            }
            x += wide
        }
        if self.tab == 3 {
            self.agent_tally(c, SETTINGS.0 - 8., mid - 0.5)
        }
        for (k, bounds, sign) in [
            (Control::Settings, SETTINGS, None),
            (Control::Close, CLOSE, Some(Glyph::Close)),
        ] {
            let (x, y, w, h) = bounds;
            self.button(c, k, bounds, c.pill(h), || {
                let ink = mix(DIM, WHITE, self.hover.amount(k));
                let at = (x + w / 2. - 7.5, y + h / 2. - 7.5);
                match sign {
                    Some(glyph) => c.glyph(glyph, at.0, at.1, 15., ink),
                    None => {
                        let t = if self.hover.target == Some(k) {
                            self.marks().hover(Moving::Gear, self.attended)
                        } else {
                            0.
                        };
                        c.moving(Moving::Gear, t, at, 15., ink, self.marks())
                    }
                }
            })
        }
    }

    // ---- The Hub ----

    fn hub_view(&self, c: &Canvas, p: Palette) {
        match self.lead() {
            Lead::Player => self.full_player(c, p),
            Lead::Card => self.player_card(c, p),
            Lead::Widgets => {
                for (i, widget) in self.widgets.iter().take(HUB_WIDGETS).enumerate() {
                    self.widget(c, p, i, widget)
                }
            }
            Lead::Favourites => {}
        }
        if self.shortcuts_visible() {
            self.tiles(c, p)
        }
        self.instruments(c, p)
    }
    fn widget(&self, c: &Canvas, p: Palette, i: usize, widget: &HubWidget) {
        let k = Control::Widget(i);
        let bounds @ (x, y, w, h) = self.widget_bounds(i);
        let r = concentric(CORNER, 16.);
        self.button(c, k, bounds, r, || {
            self.plate(c, p, bounds, r, self.heat(k));
            c.local(x, y, 1., || (widget.draw)(c, (w, h), p, self.hue))
        })
    }
    /// The body of something that can be pressed: a clear pane in Sable, a
    /// hairline cell in Dither, and a neutral face in Focus.
    pub(super) fn plate(&self, c: &Canvas, p: Palette, (x, y, w, h): Box4, r: f32, heat: f32) {
        let heat = heat.min(1.);
        match p.style {
            InterfaceStyle::Dither => {
                c.fill(x, y, w, h, r, WHITE, 0.02 + 0.05 * heat);
                let half = c.px / 2.;
                let (l, t) = (c.snap(x) + half, c.snap(y) + half);
                c.ring(l, t, w - c.px, h - c.px, r, WHITE, 0.13 + 0.14 * heat, c.px)
            }
            InterfaceStyle::Focus => c.fill(x, y, w, h, r, WHITE, 0.055 + 0.05 * heat),
            InterfaceStyle::Sable => {
                let body = [(0., WHITE, 0.1), (0.5, WHITE, 0.055), (1., WHITE, 0.045)];
                c.linear(x, y, w, h, r, false, &body);
                c.fill(x, y, w, h, r, WHITE, 0.05 * heat);
                // Light catches its upper edge and leaves at the foot.
                let half = c.px / 2.;
                let rim = [(0., WHITE, 0.26), (0.4, WHITE, 0.06), (1., WHITE, 0.11)];
                c.ring_linear(
                    x + half,
                    y + half,
                    w - c.px,
                    h - c.px,
                    r,
                    &rim,
                    1. + 0.6 * heat,
                    c.px,
                )
            }
        }
        if p.contrast {
            c.ring(x, y, w, h, r, WHITE, 0.6, 1.)
        }
    }
    /// The artwork's own light, thrown on what is around it. It is the light
    /// of the whole card. Left out in increased contrast, where nothing is
    /// tinted for its looks.
    fn cover_light(&self, c: &Canvas, p: Palette, card: Box4, r: f32, cover: Box4) {
        let Some(img) = self.player.art.as_ref().filter(|_| !p.contrast) else {
            return;
        };
        let ink = c.image_accent(img);
        let (x, y, w, h) = card;
        let (left, top, side, _) = cover;
        let from = (left + side / 2., top + side / 2.);
        let pale = c.is_pale();
        match p.style {
            InterfaceStyle::Dither => {
                // Printed on the grid round the cover, rising from its foot as
                // the light on the tiles does. It ends where the words begin,
                // and keeps to the card's round corners.
                let cell = c.grid(4.);
                let wide = w.min(left + side + 10. - x);
                let size = ((wide / cell) as usize, (h / cell) as usize);
                c.print(x, y, size, 4., self.dither.min(1.), |i, j| {
                    let (u, v) = ((i as f32 + 0.5) * cell, (j as f32 + 0.5) * cell);
                    if past_corner((u, v), h, r) {
                        return render::Tone::NONE;
                    }
                    let out = ((x + u - from.0).abs() - side / 2.).max(0.);
                    let off = ((y + v - from.1).abs() - side / 2.).max(0.);
                    let near = (1. - out.hypot(off) / 22.).max(0.);
                    render::Tone::new(near * (0.12 + 0.75 * v / h), ink)
                })
            }
            InterfaceStyle::Focus => c.fill(x, y, w, h, r, ink, if pale { 0.1 } else { 0.12 }),
            InterfaceStyle::Sable => {
                let a = if pale { 0.42 } else { 0.62 };
                let light = [
                    (0., ink, 1.),
                    (0.34, ink, 0.52),
                    (0.7, ink, 0.15),
                    (1., ink, 0.),
                ];
                c.radial(x, y, w, h, r, from, (w * 0.7, h * 1.5), &light, a)
            }
        }
    }
    /// The full player's cover lights the whole sheet it stands on. The light
    /// comes and goes with the view.
    pub(super) fn stage_light(&self, c: &Canvas, p: Palette, body: &Shape, on: Box4) {
        let share = self.views.share(State::Expanded) * self.tabs.share(0);
        if share <= 0. || self.lead() != Lead::Player || p.contrast {
            return;
        }
        let Some(img) = &self.player.art else {
            return;
        };
        let ink = c.image_accent(img);
        let (_, top, w, h) = on;
        let (x, y, side, _) = COVER;
        let from = (x + side / 2., top + y + side / 2.);
        match p.style {
            InterfaceStyle::Sable => {
                let light = [
                    (0., ink, 1.),
                    (0.34, ink, 0.56),
                    (0.7, ink, 0.16),
                    (1., ink, 0.),
                ];
                let a = if p.light { 0.4 } else { 0.7 };
                c.lit_radial(body, from, (w * 0.78, h * 0.72), &light, a * share)
            }
            InterfaceStyle::Focus => {
                let (from, to) = ((0., top + HEAD), (0., top + h));
                c.lit(
                    body,
                    from,
                    to,
                    &[(0., ink, 1.), (1., ink, 0.)],
                    0.16 * share,
                    0.,
                )
            }
            // The print is a part of the view, on the view's own grid.
            InterfaceStyle::Dither => {}
        }
    }
    pub(super) fn artwork(&self, c: &Canvas, x: f32, y: f32, size: f32, r: f32) {
        let _own = c.pale_scope(false);
        if let Some(img) = &self.player.art {
            c.rounded_image_arc(img, x, y, size, size, r, true);
        } else {
            c.fill(x, y, size, size, r, mix(self.hue, 0x101014, 0.55), 1.);
            let sign = size * 0.5;
            let at = ((size - sign) / 2., (size - sign) / 2.);
            c.glyph(Glyph::Music, x + at.0, y + at.1, sign, 0xffffff)
        }
    }
    /// Play turns into pause, and back, as one drawn mark.
    fn play_key(&self, c: &Canvas, (x, y, w, h): Box4, size: f32) {
        let t = self.marks().change(Moving::PlayPause, self.play_age);
        let t = if self.playing { t } else { 1. - t };
        let at = (x + (w - size) / 2., y + (h - size) / 2.);
        c.moving(Moving::PlayPause, t, at, size, WHITE, self.marks())
    }
    fn media_keys(&self, c: &Canvas, size: (f32, f32)) {
        for (i, shown) in self.player.buttons.into_iter().enumerate() {
            let bounds @ (x, y, w, h) = self.media_key(i);
            if !shown {
                continue;
            }
            self.button(c, Control::Media(i), bounds, c.pill(h), || {
                let side = size.1;
                let at = (x + (w - side) / 2., y + (h - side) / 2.);
                match i {
                    1 => self.play_key(c, bounds, size.0),
                    0 => c.glyph(Glyph::Prev, at.0, at.1, side, WHITE),
                    _ => c.glyph(Glyph::Next, at.0, at.1, side, WHITE),
                }
            })
        }
    }
    /// What plays, beside the favourites. The card is the way to the full
    /// player.
    fn player_card(&self, c: &Canvas, p: Palette) {
        let player = &self.player;
        let r = concentric(CORNER, 16.);
        let (x, y, _, h) = CARD;
        let k = Control::SwitchHub;
        self.plate(c, p, CARD, r, self.heat(k) * 0.6);
        let inset = (h - CARD_COVER) / 2.;
        let cover = (x + inset, y + inset, CARD_COVER, CARD_COVER);
        self.cover_light(c, p, CARD, r, cover);
        let small = concentric(r, inset).max(5.);
        self.artwork(c, x + inset, y + inset, CARD_COVER, small);
        let left = x + inset + CARD_COVER + 14.;
        self.title(c, left, y + 23., TITLES[1], 14., self.title_wide.1);
        let quiet = p.secondary_ink();
        c.text(&player.artist, left, y + 40., TITLES[1], 12., 0, quiet);
        if player.duration > 0. {
            self.track_rail(c, p, (left, TITLES[1], y + 55.), 2., 0.)
        }
        self.media_keys(c, (24., 17.));
    }
    /// The full player: the cover, the title, a rail worth touching, and the
    /// keys. The cover lights the whole of it.
    fn full_player(&self, c: &Canvas, p: Palette) {
        let player = &self.player;
        let (x, y, side, _) = COVER;
        if p.style == InterfaceStyle::Dither {
            // Down to the instruments, which have figures of their own.
            let stage = (28., HEAD, 444., self.quick_top() - HEAD);
            self.cover_light(c, p, stage, 0., COVER)
        }
        let r = concentric(CORNER, 16.);
        if p.style == InterfaceStyle::Sable {
            c.shadow(x, y, side, side, r, 9.)
        }
        self.artwork(c, x, y, side, r);
        let (left, wide, _) = RAIL;
        self.title(c, left, y + 14., TITLES[0], 17., self.title_wide.0);
        let quiet = p.secondary_ink();
        c.text(&player.artist, left, y + 36., TITLES[0], 13., 0, quiet);
        self.button(c, Control::SwitchHub, BACK, c.pill(BACK.3), || {
            let ink = mix(quiet, WHITE, self.hover.amount(Control::SwitchHub));
            c.glyph(Glyph::Grid, BACK.0 + 6.5, BACK.1 + 6.5, 15., ink)
        });
        if player.duration > 0. {
            let held = self.press.amount(Control::Scrub);
            let hot = self.hover.amount(Control::Scrub).max(held);
            self.track_rail(c, p, RAIL, 4. + 3. * hot, hot + 0.4 * held);
            let ink = mix(quiet, WHITE, held);
            let now = clock((self.progress * player.duration) as u32);
            let tabular = 1 | TABULAR;
            c.text(&now, left, 137., 60., 11., tabular, ink);
            let whole = clock(player.duration as u32);
            c.text_right(&whole, left + wide - 60., 137., 60., 11., tabular, quiet)
        }
        self.media_keys(c, (28., 20.))
    }
    /// How far along the track is. `hot` is how near the pointer is to it.
    fn track_rail(
        &self,
        c: &Canvas,
        p: Palette,
        (x, w, mid): (f32, f32, f32),
        thick: f32,
        hot: f32,
    ) {
        let along = self.progress.clamp(0., 1.);
        if p.style == InterfaceStyle::Dither && thick > 2.5 {
            // A rule of ticks: those behind the head are lit.
            let tall = 8. + 4. * hot.min(1.);
            let rule = (x, c.snap(mid - tall / 2.), w, tall);
            return c.tick_gauge(rule, along, None, self.hue, p);
        }
        let (y, at) = (mid - thick / 2., x + w * along);
        let r = thick / 2.;
        c.fill(x, y, w, thick, r, WHITE, 0.17);
        let run = (at - x).max(thick);
        if p.style == InterfaceStyle::Sable {
            let light = [(0., self.hue, 1.), (1., mix(self.hue, WHITE, 0.85), 1.)];
            c.linear(x, y, run, thick, r, true, &light)
        } else {
            c.fill(x, y, run, thick, r, WHITE, 0.88)
        }
        if self.player.seek && hot > 0. {
            // The knob comes up out of the rail under the pointer.
            let size = 5. * hot.min(1.) + 1.6 * (hot - 1.).max(0.);
            if p.style == InterfaceStyle::Sable {
                c.shadow(at - size, mid - size, size * 2., size * 2., size, 4.)
            }
            c.dot(at, mid, size.max(r), WHITE, 1.)
        }
    }
    /// A track's title. One that fits stands still. A longer one waits, runs
    /// past once and comes round to its start, while the track plays.
    fn title(&self, c: &Canvas, x: f32, y: f32, room: f32, size: f32, wide: f32) {
        const APART: f32 = 38.;
        const PACE: f32 = 26.;
        const WAIT: f32 = 2.4;
        let title = &self.player.title;
        if wide <= room || self.title_at == 0. {
            return c.text(title, x, y, room, size, 1, WHITE);
        }
        let round = wide + APART;
        let run = (self.title_at % (WAIT + round / PACE) - WAIT).max(0.) * PACE;
        // It thins out over the last few points at either end, as text that
        // runs on does, instead of being cut through a letter.
        let edge = [(0., 0.25), (4., 0.5), (8., 0.75)];
        let ends = edge.map(|(d, a)| (d, 4., a)).into_iter();
        let ends = ends.chain(edge.map(|(d, a)| (room - 4. - d, 4., a)));
        for (left, w, a) in ends.chain([(12., room - 24., 1.)]) {
            c.clip(x + left, y - size, w, size * 2., || {
                c.fade(a, || {
                    for at in [x - run, x - run + round] {
                        if at < x + left + w && at + wide > x + left {
                            c.text(title, at, y, wide + 6., size, 1, WHITE)
                        }
                    }
                })
            })
        }
    }
    /// A favourite's picture, `size` wide with its corner at `l`, `top`.
    fn hub_icon(&self, c: &Canvas, p: Palette, tile: &HubTile, (l, top): (f32, f32), size: f32) {
        use HubAction::*;
        let plate = |glyph| c.widget_icon(glyph, l, top, size, p, tile.on == Some(true));
        match &tile.icon {
            HubIcon::Tool(Search) => c.suite(2, l, top, size),
            HubIcon::Tool(Dictate) => c.suite(0, l, top, size),
            HubIcon::Tool(Capture) => c.suite(1, l, top, size),
            HubIcon::Tool(Settings) => c.suite(3, l, top, size),
            HubIcon::Tool(Ask) => c.suite(8, l, top, size),
            HubIcon::Tool(other) => plate(match other {
                ReadText => Glyph::TextScan,
                Agents => Glyph::Agents,
                Tray => Glyph::Tray,
                _ => Glyph::Lasso,
            }),
            HubIcon::Image(img) => c.image_arc(img, l, top, size, size),
            HubIcon::Glyph(glyph) => plate(*glyph),
        }
    }
    /// The favourites. The icon is the plate, so nothing is drawn round it
    /// until the pointer is there.
    fn tiles(&self, c: &Canvas, p: Palette) {
        let small = self.small_tiles();
        let (size, down, name) = if small {
            (26., 5., 40.)
        } else {
            (46., 10., 73.)
        };
        let text = if small { 11. } else { 12.5 };
        let count = self.favourites();
        for slot in 0..self.tile_count() {
            let bounds @ (x, y, w, _) = self.shortcut_bounds(slot);
            let tile = self.hub.get(slot).filter(|_| slot < count);
            let k = if tile.is_some() {
                Control::HubShortcut(slot)
            } else {
                Control::SwitchHub
            };
            self.button(c, k, bounds, concentric(CORNER, 16.), || {
                let lift = if self.marks().plays == Some(IconMotion::Lively) && self.fades {
                    self.hover.amount(k) * if self.calm { 0. } else { 1.4 }
                } else {
                    0.
                };
                let (left, top) = (x + (w - size) / 2., y + down - lift);
                let label = match tile {
                    Some(tile) => {
                        self.hub_icon(c, p, tile, (left, top), size);
                        tile.label.as_str()
                    }
                    None => {
                        self.artwork(c, left, top, size, size * 0.26);
                        "Player"
                    }
                };
                let ink = if small { p.secondary_ink() } else { WHITE };
                let ink = mix(ink, WHITE, self.hover.amount(k));
                c.text_center(label, x, y + name, w, text, 1, ink)
            })
        }
    }

    // ---- Instruments ----

    /// The quick controls, as quiet as instruments: a level is a sign, a
    /// line and a figure, a switch a sign that lights and its name.
    fn instruments(&self, c: &Canvas, p: Palette) {
        let quiet = p.secondary_ink();
        for (i, (id, name, value)) in self.controls.iter().take(3).enumerate() {
            let k = Control::Quick(i);
            let (x, y, w, h) = self.quick_cell(i);
            let mid = y + h / 2.;
            if self.slides(i, *id) {
                self.draw_level(c, p, i, if *id == 9 { Glyph::Volume } else { Glyph::Sun });
                continue;
            }
            self.button(c, k, (x - 4., y, w, h), c.pill(h).min(10.), || {
                let switch = matches!(id, 0..=2 | 12) && matches!(value.as_str(), "On" | "Off");
                let on = if switch { self.switches[i].x } else { 0. };
                let words = match (*id, value.as_str()) {
                    (7 | 8, device) if !device.is_empty() => device,
                    _ => name.as_str(),
                };
                let told = if switch || value.is_empty() || words == value {
                    0.
                } else {
                    c.measure(value, 11., 1).min(58.)
                };
                let room = w - 34. - told;
                // The last of the row ends where all else on the sheet does.
                let x = if i == 2 && told == 0. {
                    x + (room + 5. - c.measure(words, 12., 1)).max(0.)
                } else {
                    x
                };
                self.sign(c, p, control_glyph(*id), (x + 11., mid), 11., on);
                c.text(words, x + 29., mid - 0.5, room, 12., 1, WHITE);
                if told > 0. {
                    c.text_right(value, x + w - 8. - told, mid - 0.5, told, 11., 1, quiet)
                }
            })
        }
        if let Some(bounds @ (x, y, w, h)) = self.add_cell() {
            let k = Control::CustomizeStrip;
            self.button(c, k, bounds, c.pill(h).min(10.), || {
                let ink = mix(quiet, WHITE, self.hover.amount(k));
                let name = if self.controls.is_empty() {
                    "Add quick controls"
                } else {
                    "Add control"
                };
                c.glyph(Glyph::Plus, x + 8., y + h / 2. - 7., 14., ink);
                c.text(name, x + 27., y + h / 2. - 0.5, w - 28., 12., 0, ink)
            })
        }
    }
    /// A sign in a small round seat about `at`, which fills with light while
    /// what it stands for is on.
    fn sign(&self, c: &Canvas, p: Palette, glyph: Glyph, at: (f32, f32), r: f32, on: f32) {
        let (x, y, size) = (at.0 - r, at.1 - r, r * 2.);
        let round = c.pill(size);
        let dither = p.style == InterfaceStyle::Dither;
        c.fill(
            x,
            y,
            size,
            size,
            round,
            WHITE,
            if dither { 0.03 } else { 0.09 } * (1. - on),
        );
        if dither || p.contrast {
            c.ring(x, y, size, size, round, WHITE, 0.24, c.px)
        }
        let lit = if p.focus { WHITE } else { self.hue };
        c.fill(x, y, size, size, round, lit, on);
        let ink = if on > 0.5 {
            if p.focus || c.is_pale() {
                INK
            } else {
                on_light(lit)
            }
        } else {
            WHITE
        };
        let side = (r * 1.3).round();
        c.glyph(glyph, at.0 - side / 2., at.1 - side / 2., side, ink)
    }
    fn draw_level(&self, c: &Canvas, p: Palette, i: usize, glyph: Glyph) {
        let k = Control::Level(i);
        let held = self.press.amount(k);
        let hot = self.hover.amount(k).max(held);
        let v = self.levels[i].x.clamp(0., 1.);
        let (left, top, wide, h) = self.quick_cell(i);
        let mid = top + h / 2.;
        let (x, w) = Self::level_track(i);
        let q = Control::Quick(i);
        c.wash(left - 4., top + 1., 26., 26., c.pill(26.), self.heat(q));
        let quiet = p.secondary_ink();
        let glyph = if glyph == Glyph::Volume && v == 0. {
            Glyph::Mute
        } else {
            glyph
        };
        c.glyph(glyph, left + 1., mid - 8., 16., mix(quiet, WHITE, hot));
        if p.style == InterfaceStyle::Dither {
            let tall = 8. + 4. * hot;
            let rule = (x, c.snap(mid - tall / 2.), w, tall);
            c.tick_gauge(rule, v, None, self.hue, p)
        } else {
            let thick = 4. + 3. * hot;
            let (y, r) = (mid - thick / 2., thick / 2.);
            c.fill(x, y, w, thick, r, WHITE, 0.17);
            let run = (w * v).max(thick);
            if p.focus {
                c.fill(x, y, run, thick, r, WHITE, 0.88)
            } else {
                let light = [(0., self.hue, 1.), (1., mix(self.hue, WHITE, 0.85), 1.)];
                c.linear(x, y, run, thick, r, true, &light)
            }
            if hot > 0. {
                let size = 4.5 * hot + 1.2 * held;
                c.dot(x + w * v, mid, size.max(r), WHITE, 1.)
            }
        }
        let mut figure = *b"  0%";
        let n = (v * 100.).round() as u32;
        for (at, unit) in [(0, 100), (1, 10), (2, 1)] {
            if n >= unit {
                figure[at] = b'0' + (n / unit % 10) as u8
            }
        }
        let figure = std::str::from_utf8(&figure)
            .unwrap_or_default()
            .trim_start();
        let ink = mix(quiet, WHITE, hot);
        let from = x + w + 2.;
        c.text_right(
            figure,
            from,
            mid - 0.5,
            left + wide - from,
            11.,
            1 | TABULAR,
            ink,
        )
    }

    // ---- Controls ----

    fn controls_view(&self, c: &Canvas, p: Palette) {
        let quiet = p.secondary_ink();
        let r = concentric(CORNER, 16.);
        for (j, (id, name, value)) in self.drawer.iter().take(DRAWER).enumerate() {
            let bounds @ (x, y, w, h) = Self::tile(j);
            let k = Control::Quick(3 + j);
            let on = value == "On";
            let value = match (*id, value.as_str()) {
                (12, "On") => "Muted",
                (12, "Off") => "Live",
                (_, v) => v,
            };
            self.button(c, k, bounds, r, || {
                self.plate(c, p, bounds, r, self.heat(k));
                let lit = f32::from(u8::from(on));
                self.sign(c, p, control_glyph(*id), (x + 22., y + h / 2.), 14., lit);
                let room = w - 48.;
                if value.is_empty() {
                    return c.text(name, x + 43., y + h / 2. - 0.5, room, 12.5, 1, WHITE);
                }
                c.text(name, x + 43., y + 14., room, 12.5, 1, WHITE);
                c.text(value, x + 43., y + 29., room, 11., 0, quiet)
            })
        }
        self.instruments(c, p);
        self.commands(c, p)
    }
    fn commands(&self, c: &Canvas, p: Palette) {
        let playing = !self.player.title.is_empty();
        for (i, (name, _, icon)) in COMMANDS.into_iter().enumerate() {
            let k = Control::Command(i);
            let (name, icon) = match (i, playing) {
                (2, true) => ("Playing", 6),
                (2, false) => ("Shortcuts", 11),
                _ => (name, icon),
            };
            let bounds @ (x, y, w, h) = self.command(i);
            self.button(c, k, bounds, c.pill(h).min(10.), || {
                c.suite(icon, x + 5., y + 5., 18.);
                c.text(name, x + 29., y + h / 2. - 0.5, w - 30., 12., 1, WHITE)
            })
        }
        if self.engine_label.is_empty() {
            return;
        }
        let quiet = p.secondary_ink();
        for (k, x, w) in VOICE {
            let bounds = (x, self.command_top(), w, ROW);
            let (sign, words) = match (k, self.engine_label) {
                (Control::VoiceStyle, _) => (Glyph::Pencil, self.style_label),
                (_, "Cloud") => (Glyph::Cloud, "Cloud"),
                (_, "Local Server") => (Glyph::Chip, "Server"),
                (_, label) => (Glyph::Chip, label),
            };
            self.button(c, k, bounds, c.pill(ROW).min(10.), || {
                let mid = bounds.1 + ROW / 2.;
                let ink = mix(quiet, WHITE, self.hover.amount(k));
                if words == CleanupStyle::ConciseCode.label() {
                    return c.text_center(words, x, mid - 0.5, w, 10.5, 1, ink);
                }
                let room = c.measure(words, 12., 1).min(w - 32.);
                let left = x + w - 8. - room;
                c.glyph(sign, left - 19., mid - 7., 14., ink);
                c.text(words, left, mid - 0.5, room + 2., 12., 1, ink)
            })
        }
    }

    // ---- The Shelf ----

    /// What was captured or dropped: pictures with their names under them.
    fn shelf_view(&self, c: &Canvas, p: Palette) {
        let quiet = p.secondary_ink();
        if self.shelf.is_empty() {
            let near = self.drop_bloom.x.clamp(0., 1.);
            let size = 42. + 4. * near;
            let at = (250. - size / 2., TOP + 30. - size / 2.);
            c.widget_icon(Glyph::Shelf, at.0, at.1, size, p, self.dropping);
            let prompt = if self.dropping {
                "Drop to add it to the Shelf"
            } else {
                "Drop files here, or capture a region"
            };
            return c.text_center(prompt, LEFT, TOP + 74., WIDE, 13., 1, WHITE);
        }
        for (i, item) in self.shelf.iter().take(SHELF).enumerate() {
            let bounds @ (x, y, w, _) = Self::cell(i);
            let k = Control::Item(i);
            let hot = self.hover.amount(k);
            let s = 1. - 0.04 * self.press.amount(k);
            c.stretch(x + w / 2., y + PICTURE / 2., s, s, || {
                self.shelf_picture(c, p, i, item, (x, y, w, PICTURE))
            });
            // Its name, and its kind where the name has room to spare.
            let ink = mix(quiet, WHITE, hot);
            let mid = bounds.1 + PICTURE + 11.;
            let kind = c.measure(item.tag, 10.5, 0);
            let name = c.measure(&item.title, 11., 1);
            let both = !item.title.is_empty() && name + kind + 7. <= w;
            let label = if item.title.is_empty() {
                item.tag
            } else {
                &item.title
            };
            c.text(label, x + 1., mid, w - 2., 11., 1, ink);
            if both {
                c.text_right(item.tag, x + w - kind - 3., mid, kind + 2., 10.5, 0, quiet)
            }
        }
    }
    fn shelf_picture(
        &self,
        c: &Canvas,
        p: Palette,
        i: usize,
        item: &ShelfItem,
        (x, mut y, w, mut h): Box4,
    ) {
        let hot = self.hover.amount(Control::Item(i));
        let r = concentric(CORNER, 16.).min(10.);
        if item.pile {
            // The upper edges of two more behind it. What the front covers is
            // left out, as a plate lets through what is behind.
            for (n, step) in [(2., 0.), (1., SHEET)] {
                let (inset, top) = (n * 6., y + step);
                let (left, wide, half) = (x + inset, w - 2. * inset, c.px / 2.);
                c.clip(x, top, w, SHEET, || {
                    self.plate(c, p, (left, top, wide, h), r, hot);
                    // Focus gives a plate no edge, and these are little else.
                    if p.style == InterfaceStyle::Focus {
                        let (w, h) = (wide - c.px, h - c.px);
                        c.ring(left + half, top + half, w, h, r, WHITE, 0.2, c.px)
                    }
                })
            }
            (y, h) = (y + 2. * SHEET, h - 2. * SHEET)
        }
        match &item.thumb {
            Some(img) => c.inked(false, || c.rounded_image_arc(img, x, y, w, h, r, false)),
            None => {
                self.plate(c, p, (x, y, w, h), r, hot);
                let size = 22.;
                let glyph = if item.tag == "Clip" {
                    Glyph::Film
                } else {
                    item.glyph
                };
                c.widget_icon(
                    glyph,
                    x + (w - size) / 2.,
                    y + (h - size) / 2.,
                    size,
                    p,
                    false,
                )
            }
        }
        if item.tag == "Clip" && !item.detail.is_empty() {
            let started = self.clip_started.filter(|(id, _)| *id == item.id);
            let sheen = match started {
                Some((_, t)) => t,
                None if self.clip_hover == Some(i) => self.clip_sheen,
                None => 1.,
            };
            c.inked(false, || {
                c.clip_mark(x + w - 5., y + h - 19., &item.detail, 1., sheen)
            })
        }
        let half = c.px / 2.;
        c.ring(
            x + half,
            y + half,
            w - c.px,
            h - c.px,
            r,
            WHITE,
            0.12 + 0.5 * hot,
            c.px,
        )
    }
}
/// How tall a picture on the Shelf is.
const PICTURE: f32 = 48.;
/// How far each thing of a pile looks out behind the one before it.
const SHEET: f32 = 3.;
/// The way back from the full player to the favourites.
const BACK: Box4 = (432., TOP, SIGN, SIGN);

/// Ink on a light of this colour.
pub(super) fn on_light(light: u32) -> u32 {
    use render::accent::contrast;
    if contrast(0xffffff, light) >= 3. {
        0xffffff
    } else {
        0x0a0a0d
    }
}
/// The sign of a quick control, by its slot.
fn control_glyph(id: usize) -> Glyph {
    match id {
        0 => Glyph::Wifi,
        1 => Glyph::Bluetooth,
        2 => Glyph::Moon,
        3 => Glyph::Sun,
        7 | 8 => Glyph::Headphones,
        9 => Glyph::Volume,
        11 => Glyph::Ethernet,
        12 => Glyph::Mic,
        13 => Glyph::Play,
        14 => Glyph::Lock,
        15 => Glyph::DisplayOff,
        _ => Glyph::Sliders,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::player;
    use Control::*;

    fn open(tab: usize) -> Island {
        Island {
            state: State::Expanded,
            tab,
            ..Default::default()
        }
    }
    fn mid((x, y, w, h): Box4) -> (f32, f32) {
        (x + w / 2., y + h / 2.)
    }
    fn meets(i: &Island, b: Box4, k: Control) {
        let (x, y) = mid(b);
        assert_eq!(i.control(x, y + GAP * i.float.x), Some(k), "{b:?}");
    }
    fn favourites(n: usize) -> Vec<HubTile> {
        let all = HubAction::ALL.iter().cycle().take(n);
        all.map(|a| HubTile::tool(*a)).collect()
    }
    fn strip() -> Vec<(usize, String, String)> {
        [
            (9, "Volume", "40%"),
            (2, "Dark Mode", "On"),
            (3, "Brightness", "70%"),
        ]
        .map(|(id, name, value)| (id, name.into(), value.into()))
        .into()
    }
    fn widget() -> HubWidget {
        HubWidget {
            name: "Test",
            words: String::new(),
            draw: std::sync::Arc::new(|_: &Canvas, _, _, _| {}),
        }
    }
    fn item(id: u64, tag: &'static str) -> ShelfItem {
        ShelfItem {
            id,
            tag,
            title: format!("Item {id}"),
            thumb: (id.is_multiple_of(2)).then(|| {
                std::sync::Arc::new(Image {
                    width: 4,
                    height: 2,
                    pixels: [40, 120, 200, 255].repeat(8),
                })
            }),
            glyph: Glyph::File,
            pile: false,
            detail: if tag == "Clip" {
                "0:02".into()
            } else {
                String::new()
            },
        }
    }

    /// The favourites stand in the panel whatever shares it with them, clear
    /// of one another and of the instruments under them.
    #[test]
    fn favourites_keep_their_place_beside_whatever_leads() {
        for count in 1..=FAVOURITES {
            for case in 0..4 {
                let mut i = open(0);
                i.hub = favourites(count);
                match case {
                    1 => i.widgets = vec![widget(); 2],
                    2 => {
                        i.beside = true;
                        i.set_player(player())
                    }
                    3 => {
                        i.prefer_shortcuts = true;
                        i.set_player(player())
                    }
                    _ => {}
                }
                i.update(1., true);
                let tiles = count + usize::from(case == 3);
                assert_eq!(i.tile_count(), tiles);
                for slot in 0..tiles {
                    let b @ (x, y, w, h) = i.shortcut_bounds(slot);
                    assert!(x >= LEFT && x + w <= LEFT + WIDE && w >= 24.);
                    assert!(y >= TOP && y + h <= i.quick_top());
                    let k = if slot == count {
                        SwitchHub
                    } else {
                        HubShortcut(slot)
                    };
                    meets(&i, b, k);
                }
            }
        }
        // A ninth is never shown, however many the host hands over.
        let mut i = open(0);
        i.hub = favourites(FAVOURITES + 1);
        assert_eq!(i.tile_count(), FAVOURITES);
    }
    /// What plays takes the Hub, shares it or steps aside, as the user chose,
    /// and there is always a way from one to the other.
    #[test]
    fn the_player_and_the_favourites_lead_to_each_other() {
        let mut i = open(0);
        i.set_player(player());
        i.update(1., true);
        assert!(i.lead() == Lead::Player);
        meets(&i, BACK, SwitchHub);
        for n in 0..3 {
            meets(&i, i.media_key(n), Media(n));
        }
        assert_eq!(i.control(RAIL.0 + 40., RAIL.2), Some(Scrub));
        i.alternate_hub = true;
        assert!(i.lead() == Lead::Favourites && i.player_tile());
        meets(&i, i.shortcut_bounds(4), SwitchHub);
        // Beside the favourites it is a card, which opens the full player.
        i.alternate_hub = false;
        i.beside = true;
        assert!(i.strip_visible() && i.shortcuts_visible());
        assert_eq!(i.control(LEFT + 20., TOP + 20.), Some(SwitchHub));
        for n in 0..3 {
            meets(&i, i.media_key(n), Media(n));
        }
        i.alternate_hub = true;
        assert!(i.lead() == Lead::Player);
        meets(&i, BACK, SwitchHub);
        // Nothing playing: the favourites alone, whatever was showing.
        i.set_player(Player::default());
        assert!(i.lead() == Lead::Favourites && !i.alternate_hub);
        // The widgets the user chose stand where the player would.
        i.widgets = vec![widget(); HUB_WIDGETS];
        for n in 0..HUB_WIDGETS {
            meets(&i, i.widget_bounds(n), Widget(n));
        }
        i.set_player(player());
        assert!(i.lead() == Lead::Card);
    }
    #[test]
    fn a_track_keeps_real_time_and_goes_with_its_session() {
        let mut i = open(0);
        let track = player();
        assert_eq!((track.fraction(5.), track.fraction(90.)), (0.25, 1.));
        i.set_player(track);
        assert!(i.playing);
        i.set_player(Player::default());
        assert!(!i.playing && i.progress == 0. && i.shortcuts_visible());
    }
    /// Every sign answers where it is drawn, whichever of them is named, and
    /// the way out is always in the same corner.
    #[test]
    fn the_signs_answer_whichever_is_named() {
        for style in [NotchStyle::HardwareNotch, NotchStyle::FloatingPill] {
            for tab in 0..VIEWS {
                let mut i = open(tab);
                i.style = style;
                i.update(1., true);
                assert_eq!(i.indicator.x, i.tab_cell(tab).0);
                let mut end = 0.;
                for n in 0..VIEWS {
                    let (x, w) = i.tab_cell(n);
                    assert!(x >= end && w >= 24.);
                    end = x + w;
                    meets(&i, (x, SEAT.0, w, SEAT.1), Tab(n));
                }
                assert!(end <= SETTINGS.0);
                meets(&i, SETTINGS, Settings);
                meets(&i, CLOSE, Close);
            }
        }
    }
    /// The panel is only as tall as what it holds, and never taller than its
    /// window has room for.
    #[test]
    fn the_panel_is_as_tall_as_its_view() {
        let full = |tab| {
            let mut i = open(tab);
            i.controls = strip();
            i.drawer = vec![Default::default(); DRAWER];
            i.shelf = (0..8).map(|n| item(n, "File")).collect();
            i.agents.rows = vec![AgentSession::default(); 5].into();
            i.tray.power = true;
            i.widgets = vec![widget(); 3];
            i
        };
        let most = State::Expanded.size().1;
        for tab in 0..VIEWS {
            for mut i in [open(tab), full(tab)] {
                i.update(1., true);
                let h = i.panel_height();
                assert_eq!(i.size.1.x, h);
                assert!((TOP + 60. ..=most).contains(&h), "{tab} {h}");
                // Whatever can be pressed is inside the body.
                for y in 0..60 {
                    for x in 0..100 {
                        let (x, y) = (x as f32 * 5. + 2., y as f32 * 5. + 2.);
                        assert!(y < h || i.control(x, y).is_none());
                    }
                }
            }
        }
        assert!(open(1).panel_height() < full(1).panel_height());
        // Four things on the Shelf need half the room of eight.
        let mut i = full(1);
        i.shelf.truncate(4);
        assert!(i.panel_height() < full(1).panel_height() - 60.);
    }
    /// The quick strip takes the first three placements, and the Controls
    /// view lays the rest out as plates over the commands.
    #[test]
    fn placements_fill_the_strip_and_the_drawer() {
        let mut i = open(2);
        i.controls = strip();
        i.controls[2] = (12, "Mic mute".into(), "Off".into());
        // A fourth placement has no cell.
        i.controls.push((13, "Media".into(), String::new()));
        i.engine_label = "Whisper";
        i.update(1., true);
        for n in 0..3 {
            meets(&i, i.command(n), Command(n));
        }
        for (k, x, w) in VOICE {
            meets(&i, (x, i.command_top(), w, ROW), k);
        }
        meets(&i, i.quick_cell(1), Quick(1));
        meets(&i, i.quick_cell(2), Quick(2));
        assert_eq!(i.quick(2).unwrap().0, 12);
        assert!(i.quick(3).is_none() && i.add_cell().is_none());
        // The microphone switch follows its state like the other switches.
        assert_eq!(i.switches[2].x, 0.);
        i.controls[2].2 = "On".into();
        i.update(1., true);
        assert_eq!(i.switches[2].x, 1.);
        i.drawer = (0..8).map(|n| (n, "Control".into(), "On".into())).collect();
        i.update(1., true);
        for j in 0..DRAWER {
            meets(&i, Island::tile(j), Quick(3 + j));
            assert_eq!(i.quick(3 + j).unwrap().0, j);
        }
        assert!(i.quick(3 + DRAWER).is_none());
        for n in 0..3 {
            meets(&i, i.command(n), Command(n));
        }
        // With room for one more there is a way to add it.
        i.controls.truncate(2);
        meets(&i, i.add_cell().unwrap(), CustomizeStrip);
        i.controls.clear();
        meets(&i, i.add_cell().unwrap(), CustomizeStrip);
    }
    /// The Shelf lays its items out four across and two down, each a control
    /// of its own, and with nothing on it asks for a drop.
    #[test]
    fn the_shelf_is_a_grid_of_its_own() {
        let mut i = open(1);
        i.update(1., true);
        assert_eq!(i.control(90., 75.), None);
        i.shelf = (0..10)
            .map(|n| item(n, ["Shot", "OCR", "File"][n as usize % 3]))
            .collect();
        i.update(1., true);
        for n in 0..SHELF {
            let b @ (x, y, w, h) = Island::cell(n);
            assert!(x >= LEFT && x + w <= LEFT + WIDE);
            meets(&i, b, Item(n));
            assert_eq!(i.control(x + 1., y + 1.), Some(Item(n)));
            if n % 4 != 3 {
                // The gap between two cells belongs to neither.
                assert_eq!(i.control(x + w + 3., y + h / 2.), None);
            }
        }
        i.shelf.truncate(3);
        let (x, y) = mid(Island::cell(3));
        assert_eq!(i.control(x, y), None);
        // A file held over the Notch is met, and then it holds still.
        i.update(1., true);
        assert!(!i.update(0.01, false));
        i.dropping = true;
        assert!(i.update(0.01, false));
    }
    #[test]
    fn a_clip_plays_from_its_mark_at_every_scale() {
        let mut i = open(1);
        i.shelf = (0..8).map(|id| item(id, "Clip")).collect();
        for style in [
            NotchStyle::HardwareNotch,
            NotchStyle::FloatingPill,
            NotchStyle::MinimalHairline,
        ] {
            i.style = style;
            i.update(1., true);
            for scale in [
                NotchScale::Compact,
                NotchScale::Balanced,
                NotchScale::Expansive,
            ] {
                for dpi in [1., 1.25, 1.5, 2.] {
                    let k = scale.factor() * dpi;
                    let logical = |n: f32| (n * k).round() / k;
                    let gap = GAP * i.float.x;
                    for n in 0..SHELF {
                        let (x, y, w, _) = Island::cell(n);
                        let (u, v) = (logical(x + w - 15.), logical(y + PICTURE - 11. + gap));
                        assert_eq!(i.control(u, v), Some(Item(n)));
                        assert_eq!(i.clip_at(n, u, v), Some(n as u64));
                        assert_eq!(i.clip_at(n, logical(x + 3.), v), None);
                        assert_eq!(i.control(logical(x + w + 3.), v), None);
                    }
                }
            }
        }
    }
    #[test]
    fn the_rail_and_the_levels_follow_the_pointer() {
        let mut i = open(0);
        i.set_player(player());
        i.controls = strip();
        i.update(1., true);
        let level = |n: usize, at: f32| {
            let (x, w) = Island::level_track(n);
            x + w * at
        };
        let y = mid(i.quick_cell(0)).1;
        assert_eq!(i.control(level(0, 0.5), y), Some(Level(0)));
        assert_eq!(i.control(LEFT + 8., y), Some(Quick(0)));
        assert_eq!(i.control(level(2, 0.9), y), Some(Level(2)));
        meets(&i, i.quick_cell(1), Quick(1));
        assert_eq!(
            (i.levels[0].x, i.levels[2].x, i.switches[1].x),
            (0.4, 0.7, 1.)
        );
        i.pressed = Some(Scrub);
        for (x, at) in [(RAIL.0 + RAIL.1 / 2., 0.5), (900., 1.), (-50., 0.)] {
            assert!(i.drag(x));
            assert_eq!(i.progress, at);
        }
        i.pressed = Some(Level(0));
        assert!(i.drag(level(0, 0.8)));
        i.update(0.01, false);
        // A held slider follows the pointer with no lag.
        assert!((i.levels[0].x - 0.8).abs() < 0.001);
        assert_eq!(i.release(), Some((9, "80%".into())));
        i.pressed = None;
        i.update(0.01, false);
        assert!(i.level.is_some());
        // The dragged level stays until the system reports its own.
        i.controls[0].2 = "80%".into();
        i.update(0.01, false);
        assert!(i.level.is_none() && (i.levels[0].x - 0.8).abs() < 0.001);
        i.pressed = Some(Tab(1));
        assert!(!i.drag(300.))
    }
    /// Every view draws in every material and style.
    #[test]
    fn every_view_draws_in_every_world() {
        let (r, bounds) = headless(500, 266).unwrap();
        for style in InterfaceStyle::ALL {
            let prefs = Preferences {
                interface_style: *style,
                ..Default::default()
            };
            for &material in Material::ALL {
                let look = Look {
                    material,
                    ..Default::default()
                };
                let p = Palette::for_preferences(look, true, &prefs, VIOLET);
                for tab in 0..VIEWS {
                    let mut i = open(tab);
                    i.wear(&prefs);
                    i.dither = prefs.dither();
                    i.controls = strip();
                    i.drawer = strip();
                    i.shelf = (0..5).map(|n| item(n, "Clip")).collect();
                    i.agents.rows = [AgentStatus::Waiting, AgentStatus::Working]
                        .map(|state| AgentSession {
                            state,
                            ..Default::default()
                        })
                        .into();
                    i.update(1., true);
                    let mut cache = None;
                    r.frame(&mut cache, bounds, 1., |c| i.draw(c, p)).unwrap();
                    let (_, h) = i.surface_size();
                    let ink = cache.unwrap().has_ink(452., h);
                    assert!(ink, "{material:?} {style:?} {tab}")
                }
            }
        }
    }
}
