//! Live previews of an app's open windows, shown above its dock icon.
//!
//! The pictures are DWM thumbnails: the compositor scales the window's own
//! surface into a rectangle of the card. This process never reads a pixel
//! of another app. Two windows make the card. The lower one holds the panel
//! and the thumbnails. The upper one is drawn over them with the rounded
//! corners, rings, titles and the close button a thumbnail cannot have.
//!
//! Over a folder the same card shows what came last into it, which is drawn
//! by [`glance`] on the upper window. Who reads the folder: `folder_look`.
use super::*;
use ::files::{
    glance::{self, Glance},
    Skin,
};
use platform_win::discovery::{self as apps, WindowFacts};
use std::sync::Arc;
use windows::{
    core::w,
    Win32::{Graphics::Dwm::*, System::LibraryLoader::GetModuleHandleW},
};

/// Grace after the pointer leaves the icon, the bridge and the card.
pub const LEAVE: f64 = 0.22;
const FADE_IN: f32 = 0.16;
const FADE_OUT: f32 = 0.11;
/// Card padding, gap between tiles, and a tile's own padding and title row.
const PAD: f32 = 7.;
const GAP: f32 = 6.;
const SIDE: f32 = 6.;
const TITLE: f32 = 24.;
const TOP: f32 = 5.;
/// The middle of the title row: halfway from the tile's edge to the picture.
const HEAD: f32 = (TOP + TITLE) / 2.;
/// Under the picture: room for the bar of the window in use.
const FOOT: f32 = 9.;
/// The plate under a chosen tile: its share of ink, then of the accent.
const PLATE: (f32, f32) = (0.055, 0.1);
const RADIUS: f32 = 14.;
/// The corners of a picture.
const CORNER: f32 = 7.;
/// The point at the card's foot that reaches for its icon: how far, and half
/// its width where it leaves the card.
const TAIL: f32 = 6.;
const TAIL_HALF: f32 = 10.;
/// The size the card has as it leaves its icon, as a share of its own.
const SEED: f32 = 0.86;
/// How quickly it grows, and how quickly it travels to another icon.
pub const GROW: f32 = 26.;
const TRAVEL: f32 = 22.;
/// Muted rose of the close button.
const ROSE: u32 = 0xe87c86;
/// Space kept between the card and the edges of the screen, and between the
/// card and its icon.
const MARGIN: f32 = 12.;
const LIFT: f32 = 10.;
/// How far a step of the wheel goes.
const WHEEL: f32 = 72.;

/// Where the pointer is in the life of a preview.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    Idle,
    /// Resting on a running app's icon, waiting out the delay.
    Arming {
        tile: usize,
        since: f64,
    },
    Open {
        tile: usize,
    },
    /// Keep the existing window stable while crossing other apps.
    Switching {
        tile: usize,
        pending: usize,
        since: f64,
    },
    /// Off the icon and the card, inside the grace.
    Leaving {
        tile: usize,
        since: f64,
    },
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Open(usize),
    Close,
}
impl Phase {
    /// Advance by one look at the pointer. `over` is the running app's tile
    /// under it, and `inside` says it is on the card or the bridge between
    /// the icon and the card.
    pub fn step(
        &mut self,
        now: f64,
        over: Option<usize>,
        inside: bool,
        delay: f64,
        switch_delay: f64,
    ) -> Option<Change> {
        let (next, change) = match (*self, over) {
            (Self::Idle, Some(tile)) => (Self::Arming { tile, since: now }, None),
            (Self::Idle, None) => (Self::Idle, None),
            (Self::Arming { tile, since }, Some(t)) if t == tile => {
                if now - since >= delay {
                    (Self::Open { tile }, Some(Change::Open(tile)))
                } else {
                    (*self, None)
                }
            }
            // Another icon before the first opened: start its wait.
            (Self::Arming { .. }, Some(tile)) => (Self::Arming { tile, since: now }, None),
            (Self::Arming { .. }, None) => (Self::Idle, None),
            (
                Self::Open { tile } | Self::Leaving { tile, .. } | Self::Switching { tile, .. },
                Some(t),
            ) if t == tile => (Self::Open { tile }, None),
            (
                Self::Open { tile } | Self::Leaving { tile, .. } | Self::Switching { tile, .. },
                Some(pending),
            ) => {
                let since = match *self {
                    Self::Switching {
                        pending: p, since, ..
                    } if p == pending => since,
                    _ => now,
                };
                if now - since >= switch_delay {
                    (Self::Open { tile: pending }, Some(Change::Open(pending)))
                } else {
                    (
                        Self::Switching {
                            tile,
                            pending,
                            since,
                        },
                        None,
                    )
                }
            }
            (
                Self::Open { tile } | Self::Leaving { tile, .. } | Self::Switching { tile, .. },
                None,
            ) if inside => (Self::Open { tile }, None),
            (Self::Open { tile } | Self::Switching { tile, .. }, None) => {
                (Self::Leaving { tile, since: now }, None)
            }
            (Self::Leaving { since, .. }, None) => {
                if now - since >= LEAVE {
                    (Self::Idle, Some(Change::Close))
                } else {
                    (*self, None)
                }
            }
        };
        *self = next;
        change
    }
    /// The tile whose card is open.
    pub fn tile(self) -> Option<usize> {
        match self {
            Self::Open { tile } | Self::Leaving { tile, .. } | Self::Switching { tile, .. } => {
                Some(tile)
            }
            _ => None,
        }
    }
    pub fn active(self) -> bool {
        self != Self::Idle
    }
    /// The tile it may open next, and since when the pointer rests there.
    pub fn next(self) -> Option<(usize, f64)> {
        match self {
            Self::Arming { tile, since } => Some((tile, since)),
            Self::Switching { pending, since, .. } => Some((pending, since)),
            _ => None,
        }
    }
}

/// What a tile shows in place of a live picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fallback {
    /// The window has a surface the compositor can show.
    Live,
    Minimized,
    /// On another virtual desktop, or suspended by the system.
    Hidden,
    Private,
    /// The window gave no size. It may be closing.
    Unavailable,
}
impl Fallback {
    pub fn label(self) -> &'static str {
        match self {
            Self::Live => "",
            Self::Private => "Private preview",
            Self::Minimized => "Minimized",
            Self::Hidden => "On another desktop",
            Self::Unavailable => "No preview",
        }
    }
}
/// A minimized or cloaked window has no surface to scale, so its tile shows
/// the app's icon and says why.
pub fn fallback(minimized: bool, cloaked: bool, source: Option<(i32, i32)>) -> Fallback {
    if minimized {
        Fallback::Minimized
    } else if cloaked {
        Fallback::Hidden
    } else if source.is_none_or(|(w, h)| w < 2 || h < 2) {
        Fallback::Unavailable
    } else {
        Fallback::Live
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub fn contains(self, x: f32, y: f32) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
}
/// A window's shape as its tile uses it: never narrower than 4:3 nor wider
/// than 21:9, so a tall or a very wide window still gets a sensible tile.
pub fn aspect(w: i32, h: i32) -> f32 {
    if w < 2 || h < 2 {
        return 16. / 10.;
    }
    (w as f32 / h as f32).clamp(4. / 3., 21. / 9.)
}
/// Fit a picture of a given true shape inside a box, centred, with bars on
/// the two sides it does not reach.
pub fn letterbox(w: i32, h: i32, into: Rect) -> Rect {
    if w < 1 || h < 1 || into.w <= 0. || into.h <= 0. {
        return into;
    }
    let k = (into.w / w as f32).min(into.h / h as f32);
    let (pw, ph) = (w as f32 * k, h as f32 * k);
    Rect {
        x: into.x + (into.w - pw) / 2.,
        y: into.y + (into.h - ph) / 2.,
        w: pw,
        h: ph,
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    /// Card size. Never wider than the room it was given.
    pub w: f32,
    pub h: f32,
    /// Long edge of each picture.
    pub edge: f32,
    /// Each tile and the picture box inside it, before scrolling.
    pub tiles: Vec<(Rect, Rect)>,
    /// How far the row can scroll. Zero when every tile fits.
    pub scroll: f32,
}
/// Lay the card out. One window gets a picture `edges.0` wide in its own
/// clamped shape. Several share one size, `edges.1` wide, shrinking to
/// `edges.2` before the row starts to scroll. `sizes` is newest first.
pub fn layout(sizes: &[(i32, i32)], edges: (f32, f32, f32), room: f32) -> Layout {
    let n = sizes.len().max(1);
    let total = |edge: f32| n as f32 * (edge + 2. * SIDE) + (n - 1) as f32 * GAP + 2. * PAD;
    let (edge, shape) = if n == 1 {
        let (w, h) = sizes.first().copied().unwrap_or((16, 10));
        (edges.0.min(room - 2. * (PAD + SIDE)), aspect(w, h))
    } else {
        // The widest picture that lets the whole row fit, within the range.
        let fit = (room - 2. * PAD - (n - 1) as f32 * GAP) / n as f32 - 2. * SIDE;
        (fit.clamp(edges.2, edges.1), 16. / 10.)
    };
    let picture = edge / shape;
    let tile_h = TOP + TITLE + picture + FOOT;
    let tiles = (0..n)
        .map(|i| {
            let x = PAD + i as f32 * (edge + 2. * SIDE + GAP);
            (
                Rect {
                    x,
                    y: PAD,
                    w: edge + 2. * SIDE,
                    h: tile_h,
                },
                Rect {
                    x: x + SIDE,
                    y: PAD + TOP + TITLE,
                    w: edge,
                    h: picture,
                },
            )
        })
        .collect();
    let full = total(edge);
    Layout {
        w: full.min(room),
        h: tile_h + 2. * PAD,
        edge,
        tiles,
        scroll: (full - room).max(0.),
    }
}
/// The strip between an icon and its card. Crossing it keeps the preview
/// open, so the pointer can travel from one to the other. `icon` is the top
/// centre of the icon and `card` the card's box, both in screen units.
pub fn bridge(icon: (f32, f32), card: Rect) -> [(f32, f32); 4] {
    let (x, y) = icon;
    let foot = card.y + card.h;
    let left = (card.x + RADIUS).max(x - 96.);
    let right = (card.x + card.w - RADIUS).min(x + 96.);
    [(left, foot), (right, foot), (x + 4., y), (x - 4., y)]
}
pub fn in_bridge(p: (f32, f32), quad: &[(f32, f32); 4]) -> bool {
    let (top, foot) = (quad[0].1, quad[2].1);
    if foot <= top || p.1 < top || p.1 > foot {
        return false;
    }
    // Widths interpolate from the card's foot down to the icon.
    let t = (p.1 - top) / (foot - top);
    let left = quad[0].0 + (quad[3].0 - quad[0].0) * t;
    let right = quad[1].0 + (quad[2].0 - quad[1].0) * t;
    // A little slack, so a fast diagonal move does not fall off the edge.
    p.0 >= left - 10. && p.0 <= right + 10.
}

/// One window of the app being previewed.
pub struct Tile {
    pub raw: usize,
    pub pid: u32,
    pub facts: WindowFacts,
    pub source: Option<(i32, i32)>,
    /// It is the window in use.
    pub front: bool,
    thumbnail: Option<isize>,
    private: bool,
}
impl Tile {
    /// Mask before thumbnail registration. Neither the title nor a live
    /// DWM surface is needed for the app and window-number view.
    pub fn mask(&mut self, index: usize) {
        debug_assert!(self.thumbnail.is_none());
        self.private = true;
        self.facts.title = format!("Window {}", index + 1);
        self.source = None;
    }
    pub fn fallback(&self) -> Fallback {
        if self.private {
            return Fallback::Private;
        }
        fallback(self.facts.minimized, self.facts.cloaked, self.source)
    }
    /// A stand-in for stills and tests: no window behind it.
    pub fn sample(title: &str, size: (i32, i32), minimized: bool) -> Self {
        Self {
            raw: 0,
            pid: 0,
            facts: WindowFacts {
                title: title.into(),
                minimized,
                cloaked: false,
            },
            source: Some(size),
            front: false,
            thumbnail: None,
            private: false,
        }
    }
}
impl Drop for Tile {
    fn drop(&mut self) {
        if let Some(t) = self.thumbnail.take() {
            unsafe {
                let _ = DwmUnregisterThumbnail(t);
            }
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    Tile(usize),
    Close(usize),
    /// On the card of a folder.
    Folder(glance::Spot),
}
/// Paints a picture into tile `usize` where a still has no compositor.
pub type StandIn<'a> = &'a dyn Fn(&Canvas, usize, Rect);
/// How the card stands in its window while it grows out of its icon, or
/// travels from one icon to another. All of it is in the card's units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// The panel. It has the card's own size once it rests.
    pub panel: Rect,
    /// Where the icon is, from the panel's left edge.
    pub icon: f32,
    /// How far the card has grown, and how far what is on it has come.
    pub grown: f32,
    pub ink: f32,
}
impl Pose {
    pub fn rest(card: &Card, x: f32, y: f32, icon: f32) -> Self {
        Self::of((card.layout.w, card.layout.h), x, y, icon)
    }
    /// At rest, around something that is so large.
    pub fn of((w, h): (f32, f32), x: f32, y: f32, icon: f32) -> Self {
        Self {
            panel: Rect { x, y, w, h },
            icon,
            grown: 1.,
            ink: 1.,
        }
    }
    /// The point it grows from: the tip that reaches for the icon.
    fn root(self) -> (f32, f32) {
        let far = RADIUS + TAIL_HALF;
        let at = self.icon.clamp(far, (self.panel.w - far).max(far));
        (self.panel.x + at, self.panel.y + self.panel.h + TAIL)
    }
    fn scale(self) -> f32 {
        SEED + (1. - SEED) * self.grown
    }
    /// Where what is on the card starts on the panel. It keeps to the middle
    /// and to the foot while the panel has another size than its own.
    fn origin(self, (w, h): (f32, f32)) -> (f32, f32) {
        (
            self.panel.x + (self.panel.w - w) / 2.,
            self.panel.y + self.panel.h - h,
        )
    }
    /// The part of the panel that shows what is on it.
    fn within(self) -> Rect {
        Rect {
            x: self.panel.x + PAD - 2.,
            w: (self.panel.w - 2. * PAD + 4.).max(0.),
            ..self.panel
        }
    }
    /// A box of the window as it is before the card has grown, where it is
    /// now.
    fn now(self, r: Rect) -> Rect {
        let ((px, py), k) = (self.root(), self.scale());
        Rect {
            x: px + (r.x - px) * k,
            y: py + (r.y - py) * k,
            w: r.w * k,
            h: r.h * k,
        }
    }
    /// Draw on the panel, as large as it is now. `on` starts at the panel's
    /// corner and `over` at the corner of what is on it, inside its edges.
    fn draw(self, c: &Canvas, size: (f32, f32), on: impl FnOnce(), over: impl FnOnce()) {
        let ((px, py), k) = (self.root(), self.scale());
        c.stretch(px, py, k, k, || {
            c.local(self.panel.x, self.panel.y, 1., on);
            let (x, y) = self.origin(size);
            let r = self.within();
            c.clip(r.x, r.y, r.w, r.h, || c.local(x, y, 1., over))
        })
    }
    /// The panel with the point that reaches for the icon, from its corner.
    fn draw_panel(self, c: &Canvas, skin: Palette) {
        let (w, h) = (self.panel.w, self.panel.h);
        let path = outline(w, h, self.root().0 - self.panel.x);
        let Some(body) = c.path_shape(RADIUS, 0., &path, true) else {
            return;
        };
        let b = (0., 0., w, h + TAIL);
        c.inked(false, || {
            c.cast_shadow(&body, (0., 0., w, h), RADIUS, 14., skin);
            c.keyline(&body, skin);
            c.material(&body, b, skin);
            c.material_edge(&body, b, skin)
        })
    }
}
/// The card has no blur of its own behind it, so a glass skin is drawn thick
/// enough to carry what is written on it.
pub fn thick(skin: Palette) -> Palette {
    Palette {
        alpha: if skin.glass {
            skin.alpha.max(0.92)
        } else {
            skin.alpha
        },
        ..skin
    }
}
/// The card of a folder on the lower window, which has the panel alone.
pub fn draw_folder_base(c: &Canvas, glance: &Glance, skin: Palette, pose: Pose) {
    let panel = || pose.draw_panel(c, skin);
    pose.draw(c, glance.size(), panel, || {})
}
/// The same on the upper one: what came last into the folder.
pub fn draw_folder_over(c: &Canvas, glance: &Glance, skin: Palette, pose: Pose) {
    let skin = Skin::on(skin, skin.widget_accent);
    let files = || c.fade(pose.ink, || glance.draw(c, &skin));
    pose.draw(c, glance.size(), || {}, files)
}
/// What the card shows.
enum Face {
    Windows(Card),
    Folder(Box<Glance>),
}
impl Face {
    fn size(&self) -> (f32, f32) {
        match self {
            Self::Windows(card) => card.size(),
            Self::Folder(glance) => glance.size(),
        }
    }
    /// What the pointer or the keyboard is on.
    fn over(&self) -> Option<Spot> {
        match self {
            Self::Windows(card) => card.hover,
            Self::Folder(glance) => glance.over.map(Spot::Folder),
        }
    }
    fn choose(&mut self, spot: Option<Spot>, keyed: bool) {
        match self {
            Self::Windows(card) => (card.hover, card.keyed) = (spot, keyed),
            Self::Folder(glance) => {
                glance.over = match spot {
                    Some(Spot::Folder(spot)) => Some(spot),
                    _ => None,
                };
                glance.keyed = keyed
            }
        }
    }
    fn hit(&self, x: f32, y: f32) -> Option<Spot> {
        match self {
            Self::Windows(card) => card.hit(x, y),
            Self::Folder(glance) => glance.hit(x, y).map(Spot::Folder),
        }
    }
    fn ring(&self) -> Option<crate::access::Ring> {
        match self {
            Self::Windows(card) => card.ring(),
            Self::Folder(glance) => {
                let at = glance.place(glance.over.filter(|_| glance.keyed)?)?;
                Some(crate::access::Ring {
                    x: at.x,
                    y: at.y,
                    w: at.w,
                    h: at.h,
                })
            }
        }
    }
}
/// The panel's outline, with the point that reaches for the icon.
fn outline(w: f32, h: f32, at: f32) -> [Path; 11] {
    use Path::*;
    let (r, q) = (RADIUS, RADIUS * 0.42);
    let (half, foot) = (TAIL_HALF, h + TAIL);
    [
        Line(w - r, 0.),
        Curve(w - q, 0., w, q, w, r),
        Line(w, h - r),
        Curve(w, h - q, w - q, h, w - r, h),
        Line(at + half, h),
        Curve(at + half * 0.5, h, at + half * 0.3, foot, at, foot),
        Curve(at - half * 0.3, foot, at - half * 0.5, h, at - half, h),
        Line(r, h),
        Curve(q, h, 0., h - q, 0., h - r),
        Line(0., r),
        Curve(0., q, q, 0., r, 0.),
    ]
}
/// The part of a box that is inside another. None where nothing of it is.
fn common(a: Rect, b: Rect) -> Option<Rect> {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let (w, h) = (
        (a.x + a.w).min(b.x + b.w) - x,
        (a.y + a.h).min(b.y + b.h) - y,
    );
    (w >= 1. && h >= 1.).then_some(Rect { x, y, w, h })
}
/// The card as drawn: its tiles, their layout and what the pointer is on.
pub struct Card {
    pub name: String,
    pub icon: Option<Arc<Image>>,
    pub tiles: Vec<Tile>,
    pub layout: Layout,
    pub scroll: f32,
    pub hover: Option<Spot>,
    /// The keyboard put `hover` where it is, and rings it.
    pub keyed: bool,
}
impl Card {
    fn size(&self) -> (f32, f32) {
        (self.layout.w, self.layout.h)
    }
    /// The box of what the keyboard is on.
    pub fn ring(&self) -> Option<crate::access::Ring> {
        let r = match self.hover.filter(|_| self.keyed)? {
            Spot::Tile(i) => self.tile(i).0,
            Spot::Close(i) => self.close(i),
            Spot::Folder(_) => return None,
        };
        Some(crate::access::Ring {
            x: r.x,
            y: r.y,
            w: r.w,
            h: r.h,
        })
    }
    pub fn new(
        name: String,
        icon: Option<Arc<Image>>,
        tiles: Vec<Tile>,
        edges: (f32, f32, f32),
        room: f32,
    ) -> Self {
        let sizes: Vec<_> = tiles.iter().map(|t| t.source.unwrap_or((16, 10))).collect();
        Self {
            name,
            icon,
            layout: layout(&sizes, edges, room),
            tiles,
            scroll: 0.,
            hover: None,
            keyed: false,
        }
    }
    fn tile(&self, i: usize) -> (Rect, Rect) {
        let (mut tile, mut picture) = self.layout.tiles[i];
        tile.x -= self.scroll;
        picture.x -= self.scroll;
        (tile, picture)
    }
    fn close(&self, i: usize) -> Rect {
        // Its right edge is the picture's, and it is centred on the title.
        let tile = self.tile(i).0;
        Rect {
            x: tile.x + tile.w - SIDE - 22.,
            y: tile.y + HEAD - 11.,
            w: 22.,
            h: 22.,
        }
    }
    /// The corner of a tile that closes its window: all of it, from the
    /// tile's edges to the picture, so the button is hard to miss.
    fn corner(&self, i: usize) -> Rect {
        let tile = self.tile(i).0;
        Rect {
            x: tile.x + tile.w - SIDE - 26.,
            y: tile.y,
            w: SIDE + 26.,
            h: TOP + TITLE,
        }
    }
    /// What a tile's picture covers: a live window keeps its own shape, and
    /// a tile without one takes the whole box.
    fn picture(&self, i: usize) -> Rect {
        let tile = &self.tiles[i];
        let whole = self.tile(i).1;
        match tile.source.filter(|_| tile.fallback() == Fallback::Live) {
            Some((w, h)) => letterbox(w, h, whole),
            None => whole,
        }
    }
    fn chosen(&self, i: usize) -> bool {
        matches!(self.hover, Some(Spot::Tile(k) | Spot::Close(k)) if k == i)
    }
    /// The card's panel at a height, as one flat colour, with the plate of a
    /// chosen tile on it. Both layers use it: the upper one cuts a picture's
    /// square corners back with the colour the lower one has there.
    fn ground(&self, skin: Palette, y: f32, chosen: bool) -> u32 {
        let panel = mix(skin.raised, skin.base, y / (self.layout.h + TAIL));
        if !chosen {
            return panel;
        }
        let (wash, tint) = PLATE;
        let tint = if skin.focus { 0. } else { tint };
        mix(
            mix(panel, skin.widget_accent, tint),
            flip_if(skin.light, WHITE),
            wash,
        )
    }
    /// What is at a point of the card, in the card's own units.
    pub fn hit(&self, x: f32, y: f32) -> Option<Spot> {
        (0..self.tiles.len()).find_map(|i| {
            if self.corner(i).contains(x, y) {
                Some(Spot::Close(i))
            } else if self.tile(i).0.contains(x, y) {
                Some(Spot::Tile(i))
            } else {
                None
            }
        })
    }
    /// The panel and everything under the pictures.
    pub fn draw_base(&self, c: &Canvas, skin: Palette, pose: Pose) {
        let tiles = || {
            let _ink = c.pale_scope(skin.light);
            c.fade(pose.ink, || {
                for i in 0..self.tiles.len() {
                    self.draw_well(c, skin, i)
                }
            })
        };
        pose.draw(c, self.size(), || pose.draw_panel(c, skin), tiles)
    }
    /// The plate of a chosen tile, and what stands where a picture will be.
    fn draw_well(&self, c: &Canvas, skin: Palette, i: usize) {
        if self.chosen(i) {
            let Rect { x, y, w, h } = self.tile(i).0;
            if !skin.focus {
                c.fill(x, y, w, h, 10., skin.widget_accent, PLATE.1)
            }
            c.fill(x, y, w, h, 10., WHITE, PLATE.0)
        }
        let Rect { x, y, w, h } = self.picture(i);
        let state = self.tiles[i].fallback();
        if state == Fallback::Live {
            // Dark until the compositor has the picture.
            return c.inked(false, || c.fill(x, y, w, h, CORNER, 0x060607, 1.));
        }
        // A window that is put away left its place: a hollow, not a card.
        let shade: &[(f32, u32, f32)] = if skin.light {
            &[(0., 0, 0.1), (0.35, 0, 0.045), (1., 0, 0.03)]
        } else {
            &[(0., 0, 0.42), (0.35, 0, 0.24), (1., 0, 0.16)]
        };
        c.linear(x, y, w, h, CORNER, false, shade);
        if skin.dither > 0. {
            // It thins out from the foot, where the window went.
            let pitch = c.grid(4.);
            let (cols, rows) = ((w / pitch) as usize, (h * 0.13 / pitch) as usize);
            let left = x + (w - cols as f32 * pitch) / 2.;
            let top = y + h - (rows as f32 + 1.) * pitch;
            c.print(left, top, (cols.max(1), rows), pitch, 1., |i, j| {
                let across = (i as f32 + 0.5) / cols.max(1) as f32 * 2. - 1.;
                let up = (j + 1) as f32 / rows.max(1) as f32;
                Tone::new(0.5 * up * up * (1. - across * across), skin.ink())
            })
        }
        let s = (h * 0.4).min(44.);
        let (ix, iy) = (c.snap(x + (w - s) / 2.), c.snap(y + (h - s) / 2. - 9.));
        c.fade(if self.chosen(i) { 1. } else { 0.82 }, || {
            match &self.icon {
                Some(icon) => c.image_arc(icon, ix, iy, s, s),
                None => c.widget_icon(Glyph::Window, ix, iy, s, skin, false),
            }
        });
        let label = state.label();
        let mark = state == Fallback::Minimized;
        let lead = if mark { 14. } else { 0. };
        let wide = c.measure(label, 10.5, 1) + 16. + lead;
        let (bx, by) = (c.snap(x + (w - wide) / 2.), c.snap(iy + s + 6.));
        if state != Fallback::Private {
            c.fill(bx, by, wide, 18., c.pill(18.), WHITE, 0.09);
        }
        if mark {
            c.glyph(Glyph::Minus, bx + 7., by + 3.5, 11., LIGHT)
        }
        c.text_center(label, bx + lead, by + 9., wide - lead, 10.5, 1, LIGHT)
    }
    /// Have the compositor put the windows' pictures where they are now.
    fn show_pictures(&self, pose: Pose, scale: f32, alpha: f32) {
        let (left, top) = pose.origin(self.size());
        for (i, tile) in self.tiles.iter().enumerate() {
            let Some(thumb) = tile.thumbnail else {
                continue;
            };
            let mut whole = self.picture(i);
            (whole.x, whole.y) = (whole.x + left, whole.y + top);
            let (sw, sh) = tile.source.unwrap_or((16, 10));
            // The compositor does not cut a picture at the edges of the
            // card. Of one that lies partly past them it is asked for the
            // part that shows.
            let shows = common(whole, pose.within());
            let part = shows.unwrap_or(whole);
            let cut = |at: f32, from: f32, whole: f32, size: i32| {
                ((at - from) / whole.max(1.) * size as f32).round() as i32
            };
            let dest = pose.now(part);
            let px = |v: f32| (v * scale).round() as i32;
            let _ = unsafe {
                DwmUpdateThumbnailProperties(
                    thumb,
                    &DWM_THUMBNAIL_PROPERTIES {
                        dwFlags: DWM_TNP_RECTDESTINATION
                            | DWM_TNP_RECTSOURCE
                            | DWM_TNP_OPACITY
                            | DWM_TNP_VISIBLE
                            | DWM_TNP_SOURCECLIENTAREAONLY,
                        rcDestination: RECT {
                            left: px(dest.x),
                            top: px(dest.y),
                            right: px(dest.x + dest.w),
                            bottom: px(dest.y + dest.h),
                        },
                        rcSource: RECT {
                            left: cut(part.x, whole.x, whole.w, sw),
                            top: cut(part.y, whole.y, whole.h, sh),
                            right: cut(part.x + part.w, whole.x, whole.w, sw),
                            bottom: cut(part.y + part.h, whole.y, whole.h, sh),
                        },
                        opacity: (alpha * pose.ink).round() as u8,
                        fVisible: shows.is_some().into(),
                        fSourceClientAreaOnly: false.into(),
                    },
                )
            };
        }
    }
    /// The edges of the chosen tile. Its plate has the rim its card has, and
    /// the picture is framed in the accent: that is the window a click opens.
    fn choose(c: &Canvas, skin: Palette, tile: Rect, picture: Rect) {
        let (x, y, w, h) = (tile.x, tile.y, tile.w, tile.h);
        if skin.contrast {
            return c.ring(x + 0.5, y + 0.5, w - 1., h - 1., 9.5, WHITE, 0.65, 1.);
        }
        c.inked(false, || {
            let k = if skin.light { 2.4 } else { 1. };
            let rim = [
                (0., 0xffffff, 0.3 * k),
                (0.35, 0xffffff, 0.09 * k),
                (1., 0xffffff, 0.14 * k),
            ];
            c.ring_linear(x, y, w, h, 10., &rim, 1., c.px)
        });
        let (ink, alpha) = if skin.focus {
            (WHITE, 0.34)
        } else if skin.light {
            (skin.widget_accent, 0.9)
        } else {
            (mix(skin.widget_accent, WHITE, 0.25), 0.85)
        };
        let (x, y, w, h) = (picture.x, picture.y, picture.w, picture.h);
        let r = CORNER + 0.25;
        c.ring(x - 0.25, y - 0.25, w + 0.5, h + 0.5, r, ink, alpha, 1.5)
    }
    /// The bar under the window in use, as the Dock has one under its app.
    fn mark(c: &Canvas, skin: Palette, tile: Rect, hot: bool) {
        let (x, y) = (tile.x + tile.w / 2., tile.y + tile.h - FOOT / 2.);
        let ink = if skin.focus {
            WHITE
        } else if skin.light || skin.contrast {
            skin.widget_accent
        } else {
            mix(skin.widget_accent, WHITE, 0.45)
        };
        let r = if skin.dither > 0. { 0. } else { 1.25 };
        let wide = if hot { 28. } else { 22. };
        c.fill(c.snap(x - wide / 2.), c.snap(y - 1.), wide, 2.5, r, ink, 1.)
    }
    /// What goes over the pictures: rounded corners, rings, titles and the
    /// close button. `stand_in` paints a picture where a still has no
    /// compositor to do it.
    pub fn draw_over(&self, c: &Canvas, skin: Palette, pose: Pose, stand_in: Option<StandIn>) {
        let tiles = || {
            for i in 0..self.tiles.len() {
                self.draw_window(c, skin, i, stand_in);
                let _ink = c.pale_scope(skin.light);
                c.fade(pose.ink, || self.draw_head(c, skin, i))
            }
        };
        pose.draw(c, self.size(), || {}, tiles)
    }
    /// What stands on the card at rest, and nothing of the panel: the page in
    /// Settings draws that itself. `live` paints a window's picture.
    pub fn draw_content(&self, c: &Canvas, skin: Palette, live: StandIn) {
        let _ink = c.pale_scope(skin.light);
        for i in 0..self.tiles.len() {
            self.draw_well(c, skin, i);
            if self.tiles[i].fallback() == Fallback::Live {
                c.inked(false, || live(c, i, self.picture(i)))
            }
            self.draw_head(c, skin, i)
        }
    }
    /// Round the corners of a live picture with the colour that is round it.
    fn draw_window(&self, c: &Canvas, skin: Palette, i: usize, stand_in: Option<StandIn>) {
        if self.tiles[i].fallback() != Fallback::Live {
            return;
        }
        let p = self.picture(i);
        let (Rect { x, y, w, h }, foot) = (p, p.y + p.h);
        let back = |y| self.ground(skin, y, self.chosen(i));
        c.inked(false, || match stand_in {
            // A still has one layer and no compositor: paint the picture
            // where the hole would be, then round its corners.
            Some(paint) => {
                paint(c, i, p);
                let (r, ink) = (CORNER + 1.5, back((y + foot) / 2.));
                c.ring(x - 1.5, y - 1.5, w + 3., h + 3., r, ink, 1., 3.)
            }
            None => {
                // Only the corners outlast the hole. The panel is darker at
                // the lower two.
                let half = h / 2.;
                c.fill(x, y, w, half, 0., back(y), 1.);
                c.fill(x, y + half, w, half, 0., back(foot), 1.);
                if let Some(hole) = c.round(x, y, w, h, CORNER) {
                    c.punch(&hole)
                }
            }
        })
    }
    /// A tile's rings, its title, its mark and its close button.
    fn draw_head(&self, c: &Canvas, skin: Palette, i: usize) {
        let t = &self.tiles[i];
        let (tile, on_tile) = (self.tile(i).0, self.chosen(i));
        let picture = self.picture(i);
        let Rect { x, y, w, h } = picture;
        let r = CORNER - 0.5;
        c.ring(x + 0.5, y + 0.5, w - 1., h - 1., r, WHITE, 0.11, 1.);
        if on_tile {
            Self::choose(c, skin, tile, picture)
        }
        if t.front {
            Self::mark(c, skin, tile, on_tile)
        }
        let ty = tile.y + HEAD;
        if let Some(icon) = &self.icon {
            c.image_arc(icon, tile.x + SIDE + 1., ty - 7.5, 15., 15.)
        }
        let title = if t.facts.title.is_empty() {
            &self.name
        } else {
            &t.facts.title
        };
        // The chosen window's title leads, and without one the title of the
        // window in use. The rest step back.
        let led = match self.hover {
            Some(_) => !on_tile,
            None => !t.front && self.tiles.iter().any(|t| t.front),
        };
        c.fade(if led && !skin.contrast { 0.74 } else { 1. }, || {
            let room = tile.w - 2. * SIDE - if on_tile { 48. } else { 22. };
            c.text(title, tile.x + SIDE + 22., ty, room, 12., 1, WHITE)
        });
        // The close button shows on the tile under the pointer.
        if !on_tile {
            return;
        }
        let b = self.close(i);
        let hot = self.hover == Some(Spot::Close(i));
        let radius = c.pill(b.h);
        let (fill, alpha) = if hot { (ROSE, 0.24) } else { (WHITE, 0.08) };
        c.fill(b.x, b.y, b.w, b.h, radius, fill, alpha);
        // At rest it is only a face. The edge comes with the pointer, and
        // with increased contrast.
        if hot || skin.contrast {
            let (x, y, r) = (b.x + 0.5, b.y + 0.5, radius - 0.5);
            c.ring(x, y, b.w - 1., b.h - 1., r, fill, 0.52, 1.)
        }
        let ink = match (hot, skin.light) {
            (false, _) => LIGHT,
            (true, true) => 0x982432,
            (true, false) => 0xffd5d9,
        };
        c.glyph(Glyph::Close, b.x + 5., b.y + 5., 12., ink)
    }
}
fn flip_if(pale: bool, n: u32) -> u32 {
    if pale {
        flip(n)
    } else {
        n
    }
}

/// The two windows of an open preview and what they show.
struct Shown {
    face: Face,
    tile: usize,
    /// Card position on screen, in pixels, and the scale it is drawn at.
    place: RECT,
    scale: f32,
    /// Top centre of the icon on screen, in pixels.
    icon: (f32, f32),
    closing: bool,
    /// The work area it was placed in, which tells one display from another.
    work: RECT,
    /// Where its panel comes from, if it is on its way from another icon,
    /// and whether it brings other windows with it.
    from: Option<Panel>,
    fresh: bool,
}
/// A panel on screen, in pixels, and where along the screen its icon is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Panel {
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    icon: f32,
}
impl Panel {
    /// The way from `self` to another, `t` of it still to go.
    fn toward(self, to: Self, t: f32) -> Self {
        let mix = |a: f32, b: f32| b + (a - b) * t;
        Self {
            left: mix(self.left, to.left),
            top: mix(self.top, to.top),
            right: mix(self.right, to.right),
            bottom: mix(self.bottom, to.bottom),
            icon: mix(self.icon, to.icon),
        }
    }
}
/// Where a card of this size goes, in pixels: over its icon, and all of it
/// in the work area.
fn place((w, h): (f32, f32), anchor: (f32, f32), work: RECT, scale: f32) -> RECT {
    let (w, h) = ((w * scale).round() as i32, (h * scale).round() as i32);
    let edge = (MARGIN * scale) as i32;
    let left = ((anchor.0 - w as f32 / 2.).round() as i32).clamp(
        work.left + edge,
        (work.right - edge - w).max(work.left + edge),
    );
    let bottom = (anchor.1 - LIFT * scale).round() as i32;
    let top = (bottom - h).max(work.top);
    RECT {
        left,
        top,
        right: left + w,
        bottom: top + h,
    }
}
/// The most a card over this icon may take, in units.
pub fn room(anchor: (f32, f32), work: RECT, scale: f32) -> (f32, f32) {
    let high = (anchor.1 - work.top as f32) / scale;
    (
        (work.right - work.left) as f32 / scale - 2. * MARGIN,
        high - LIFT - MARGIN,
    )
}
impl Shown {
    fn rest(&self) -> Panel {
        Panel {
            left: self.place.left as f32,
            top: self.place.top as f32,
            right: self.place.right as f32,
            bottom: self.place.bottom as f32,
            icon: self.icon.0,
        }
    }
    /// The panel with `t` of its way still to go.
    fn panel(&self, t: f32) -> Panel {
        let to = self.rest();
        self.from.map_or(to, |from| from.toward(to, t))
    }
    /// The window that holds the panel all the way, with the tip under it.
    fn bounds(&self, t: f32) -> RECT {
        let mut b = self.place;
        if let Some(from) = self.from.filter(|_| t != 0.) {
            b.left = b.left.min(from.left.floor() as i32);
            b.top = b.top.min(from.top.floor() as i32);
            b.right = b.right.max(from.right.ceil() as i32);
            b.bottom = b.bottom.max(from.bottom.ceil() as i32)
        }
        b.bottom += (TAIL * self.scale).ceil() as i32;
        b
    }
    fn pose(&self, b: RECT, grown: f32, t: f32) -> Pose {
        let (p, k) = (self.panel(t), self.scale);
        Pose {
            panel: Rect {
                x: (p.left - b.left as f32) / k,
                y: (p.top - b.top as f32) / k,
                w: (p.right - p.left) / k,
                h: (p.bottom - p.top) / k,
            },
            icon: (p.icon - p.left) / k,
            grown,
            // What it brings comes in once the panel is well on its way.
            ink: if self.fresh {
                ((0.7 - t) / 0.7).clamp(0., 1.)
            } else {
                1.
            },
        }
    }
}
pub struct Previews {
    pub phase: Phase,
    pub private: bool,
    /// The window in use, marked on its tile.
    pub front: usize,
    wins: Option<[Window; 2]>,
    cache: [Option<Cache>; 2],
    shown: Option<Shown>,
    reveal: Spring,
    /// How far the card has grown out of its icon, and how much of the way
    /// to another icon is still to go.
    grow: Spring,
    travel: Spring,
    /// Something on it changed, it is on its way somewhere, and the skin it
    /// was last drawn in.
    dirty: bool,
    moving: bool,
    skin: Option<Palette>,
}
impl Default for Previews {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            private: false,
            front: 0,
            wins: None,
            cache: Default::default(),
            shown: None,
            reveal: Spring::default(),
            grow: Spring::default(),
            travel: Spring::default(),
            dirty: false,
            moving: false,
            skin: None,
        }
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_GETOBJECT => {
            crate::access::object(hwnd, w, l).unwrap_or_else(|| DefWindowProcW(hwnd, msg, w, l))
        }
        WM_DESTROY => {
            crate::access::gone(hwnd);
            LRESULT(0)
        }
        // The card closes with the pointer. It is never closed from outside.
        WM_CLOSE => LRESULT(0),
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}
pub(super) fn window() -> Result<Window> {
    unsafe {
        let instance = HINSTANCE(GetModuleHandleW(None)?.0);
        // A second registration fails and the first class is used.
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            lpszClassName: w!("Sable.Preview"),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        });
        let win = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            w!("Sable.Preview"),
            w!("Sable Preview"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(instance),
            None,
        )
        .map(Window)?;
        frameless(win.0);
        Ok(win)
    }
}
pub(super) fn thumbnail(dest: HWND, raw: usize) -> Option<(isize, (i32, i32))> {
    unsafe {
        let t = DwmRegisterThumbnail(dest, HWND(raw as _)).ok()?;
        match DwmQueryThumbnailSourceSize(t) {
            Ok(size) => Some((t, (size.cx, size.cy))),
            Err(_) => {
                let _ = DwmUnregisterThumbnail(t);
                None
            }
        }
    }
}
impl Previews {
    pub fn owns(&self, hwnd: HWND) -> bool {
        self.wins
            .as_ref()
            .is_some_and(|w| w.iter().any(|w| w.0 == hwnd))
    }
    /// A preview is up, or fading out.
    pub fn open(&self) -> bool {
        self.shown.is_some()
    }
    /// Tiles showing a live picture, and tiles in all.
    pub fn counts(&self) -> (usize, usize) {
        self.card().map_or((0, 0), |(card, ..)| {
            let live = card.tiles.iter().filter(|t| t.thumbnail.is_some());
            (live.count(), card.tiles.len())
        })
    }
    /// Where the card is on screen.
    pub fn place(&self) -> Option<RECT> {
        self.shown.as_ref().map(|s| s.place)
    }
    pub fn tile(&self) -> Option<usize> {
        self.shown.as_ref().filter(|s| !s.closing).map(|s| s.tile)
    }
    /// The card with its place and scale, and the window its targets are on,
    /// for the keyboard and for a screen reader.
    pub fn card(&self) -> Option<(&Card, RECT, f32)> {
        let s = self.shown.as_ref().filter(|s| !s.closing)?;
        match &s.face {
            Face::Windows(card) => Some((card, s.place, s.scale)),
            Face::Folder(_) => None,
        }
    }
    /// The same for the card of a folder.
    pub fn glance(&self) -> Option<(&Glance, RECT, f32)> {
        let s = self.shown.as_ref().filter(|s| !s.closing)?;
        match &s.face {
            Face::Folder(glance) => Some((glance, s.place, s.scale)),
            Face::Windows(_) => None,
        }
    }
    /// What the card of a folder has to know, and the tickets nobody waits
    /// for.
    pub fn wants(&mut self) -> (Vec<::files::preview::Ask>, Vec<u64>) {
        match self.shown.as_mut().map(|s| &mut s.face) {
            Some(Face::Folder(glance)) => glance.wants(),
            _ => Default::default(),
        }
    }
    /// The card of a folder, to change something on it. It is drawn again,
    /// and goes to its new size where it has another one after that.
    pub fn change<T>(&mut self, change: impl FnOnce(&mut Glance) -> T) -> Option<T> {
        let t = self.travel.x;
        let s = self.shown.as_mut().filter(|s| !s.closing)?;
        let Face::Folder(glance) = &mut s.face else {
            return None;
        };
        let was = glance.size();
        let done = change(glance);
        self.dirty = true;
        if glance.size() != was {
            let from = s.panel(t);
            s.place = place(s.face.size(), s.icon, s.work, s.scale);
            (s.from, s.fresh) = (Some(from), true);
            self.travel = Spring::new(1.)
        }
        Some(done)
    }
    pub fn hwnd(&self) -> Option<HWND> {
        self.wins.as_ref().map(|w| w[1].0)
    }
    /// Put the keyboard on a tile, or on the close button of one.
    pub fn choose(&mut self, spot: Option<Spot>) {
        if let Some(s) = &mut self.shown {
            s.face.choose(spot, spot.is_some());
            self.dirty = true
        }
    }
    /// Whether a screen point is on the card or the bridge down to the icon.
    pub fn inside(&self, x: i32, y: i32) -> bool {
        let Some(s) = self.shown.as_ref().filter(|s| !s.closing) else {
            return false;
        };
        let card = Rect {
            x: s.place.left as f32,
            y: s.place.top as f32,
            w: (s.place.right - s.place.left) as f32,
            h: (s.place.bottom - s.place.top) as f32,
        };
        let p = (x as f32, y as f32);
        card.contains(p.0, p.1) || in_bridge(p, &bridge(s.icon, card))
    }
    /// Open the preview for a tile. `windows` are the app's windows, newest
    /// first, each checked again here. `anchor` is the top centre of the
    /// icon on screen and `work` the monitor's work area, both in pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        tile: usize,
        name: String,
        icon: Option<Arc<Image>>,
        windows: &[(usize, u32)],
        anchor: (f32, f32),
        work: RECT,
        scale: f32,
        edges: (f32, f32, f32),
        trusted: bool,
    ) -> Result<bool> {
        let base = self.lower()?;
        // Drop the previous card's thumbnails before registering new ones.
        let last = self.leave(work, scale);
        let tiles: Vec<Tile> = windows
            .iter()
            .enumerate()
            .filter_map(|(index, &(raw, pid))| {
                // The shell's own demo windows in a proof are passed as
                // trusted. Everything else is checked at the moment of use.
                let facts = if trusted {
                    Some(WindowFacts::default())
                } else {
                    apps::window_facts(raw, pid)
                }?;
                let mut tile = Tile {
                    raw,
                    pid,
                    facts,
                    source: None,
                    front: raw == self.front,
                    thumbnail: None,
                    private: false,
                };
                if self.private {
                    tile.mask(index);
                } else if !tile.facts.minimized && !tile.facts.cloaked {
                    if let Some((t, size)) = thumbnail(base, raw) {
                        tile.thumbnail = Some(t);
                        tile.source = Some(size)
                    }
                }
                Some(tile)
            })
            .collect();
        if tiles.is_empty() {
            self.hide(true);
            return Ok(false);
        }
        let room = (work.right - work.left) as f32 / scale - 2. * MARGIN;
        let card = Card::new(name, icon, tiles, edges, room);
        self.arrive(Face::Windows(card), tile, anchor, work, scale, last);
        Ok(true)
    }
    /// The same for a folder and what came last into it.
    pub fn show_folder(
        &mut self,
        tile: usize,
        glance: Box<Glance>,
        anchor: (f32, f32),
        work: RECT,
        scale: f32,
    ) -> Result<()> {
        self.lower()?;
        let last = self.leave(work, scale);
        self.arrive(Face::Folder(glance), tile, anchor, work, scale, last);
        Ok(())
    }
    /// The lower of the two windows, which are made for the first card.
    fn lower(&mut self) -> Result<HWND> {
        if self.wins.is_none() {
            // It comes first, so the upper one is created above it.
            self.wins = Some([window()?, window()?])
        }
        Ok(self.wins.as_ref().unwrap()[0].0)
    }
    /// Take the card away that is there. The next one goes on from where it
    /// was, on the same display.
    fn leave(&mut self, work: RECT, scale: f32) -> Option<(Panel, usize)> {
        let was = self.shown.take()?;
        let same = was.work == work && was.scale == scale;
        same.then(|| (was.panel(self.travel.x), was.tile))
    }
    fn arrive(
        &mut self,
        face: Face,
        tile: usize,
        anchor: (f32, f32),
        work: RECT,
        scale: f32,
        last: Option<(Panel, usize)>,
    ) {
        self.shown = Some(Shown {
            place: place(face.size(), anchor, work, scale),
            face,
            tile,
            scale,
            icon: anchor,
            closing: false,
            work,
            from: last.map(|(panel, _)| panel),
            fresh: last.is_some_and(|(_, was)| was != tile),
        });
        // Over another icon the card travels there and takes its windows in
        // on the way. A first one grows out of its icon.
        if last.is_some() {
            self.travel = Spring::new(1.)
        } else {
            self.travel = Spring::default();
            self.reveal = Spring::default();
            self.grow = Spring::default()
        }
        self.dirty = true
    }
    /// Start closing. `now` skips the fade.
    pub fn hide(&mut self, now: bool) {
        if let Some(s) = &mut self.shown {
            s.closing = true;
            self.dirty = true
        }
        if now {
            self.finish()
        }
    }
    fn finish(&mut self) {
        self.shown = None;
        self.reveal = Spring::default();
        self.grow = Spring::default();
        self.travel = Spring::default();
        (self.dirty, self.moving, self.skin) = (false, false, None);
        if let Some(wins) = &self.wins {
            for w in wins {
                unsafe {
                    let _ = ShowWindow(w.0, SW_HIDE);
                }
            }
        }
    }
    /// Release the windows and their drawing surfaces. Called when previews
    /// are turned off, and by the idle trim.
    pub fn release(&mut self) {
        self.finish();
        self.cache = Default::default();
        self.wins = None;
        self.phase = Phase::Idle
    }
    pub fn hover(&mut self, screen: Option<(i32, i32)>) -> Option<Spot> {
        let s = self.shown.as_mut()?;
        let spot = screen.and_then(|(x, y)| {
            s.face.hit(
                (x - s.place.left) as f32 / s.scale,
                (y - s.place.top) as f32 / s.scale,
            )
        });
        if s.face.over() != spot {
            s.face.choose(spot, false);
            self.dirty = true
        }
        spot
    }
    /// A turn of the wheel. What is in a file glides by a whole step of it,
    /// where things may move.
    pub fn scroll(&mut self, notches: f32, glides: bool) {
        let whole = glides && notches.fract() == 0.;
        self.dirty |= match self.shown.as_mut().map(|s| &mut s.face) {
            Some(Face::Windows(card)) => {
                let to = (card.scroll - notches * WHEEL).clamp(0., card.layout.scroll);
                std::mem::replace(&mut card.scroll, to) != to
            }
            Some(Face::Folder(glance)) => glance.turn(f64::from(-notches * WHEEL), whole),
            None => false,
        }
    }
    /// The window behind a spot, for a click.
    pub fn target(&self, spot: Spot) -> Option<(usize, u32)> {
        let (Spot::Tile(i) | Spot::Close(i)) = spot else {
            return None;
        };
        let tile = self.card()?.0.tiles.get(i)?;
        Some((tile.raw, tile.pid))
    }
    /// Draw and place the card. Returns whether it is still moving.
    pub fn paint(
        &mut self,
        renderer: &Renderer,
        skin: Palette,
        t: f64,
        dt: f32,
        instant: bool,
    ) -> Result<bool> {
        let Some(s) = self.shown.as_mut() else {
            return Ok(false);
        };
        if let Face::Folder(glance) = &mut s.face {
            self.dirty |= glance.wake_at().is_some_and(|at| at <= t);
            self.dirty |= glance.step(dt.into(), t);
            if self.dirty {
                // What it finds out it has to know is asked for after this.
                glance.lay(s.scale, renderer, t)
            }
        }
        let Some(wins) = self.wins.as_ref() else {
            return Ok(false);
        };
        let skin = thick(skin);
        // At rest the compositor keeps the pictures live by itself.
        if !self.dirty && !self.moving && self.skin == Some(skin) {
            return Ok(false);
        }
        let (dt, open) = (dt.min(0.05), !s.closing);
        let mut moving = self.reveal.fade(open, FADE_IN, FADE_OUT, dt, instant);
        if s.closing && !moving {
            self.finish();
            return Ok(false);
        }
        let grown = if open { 1. } else { 0. };
        moving |= self.grow.step(grown, GROW, dt, instant);
        moving |= self.travel.step(0., TRAVEL, dt, instant);
        (self.dirty, self.moving, self.skin) = (false, moving, Some(skin));
        let b = s.bounds(self.travel.x);
        let pose = s.pose(b, self.grow.x, self.travel.x);
        let alpha = (255. * self.reveal.x).round() as u8;
        let face = &s.face;
        renderer.frame(&mut self.cache[0], b, s.scale, |c| match face {
            Face::Windows(card) => card.draw_base(c, skin, pose),
            Face::Folder(glance) => draw_folder_base(c, glance, skin, pose),
        })?;
        renderer.frame(&mut self.cache[1], b, s.scale, |c| {
            match face {
                Face::Windows(card) => card.draw_over(c, skin, pose, None),
                Face::Folder(glance) => draw_folder_over(c, glance, skin, pose),
            }
            if let Some(ring) = face.ring() {
                let (w, h) = face.size();
                let within = crate::access::Ring { x: 0., y: 0., w, h };
                let (x, y) = pose.origin((w, h));
                c.local(x, y, 1., || {
                    crate::access::draw_ring(c, skin, skin.widget_accent, ring, Some(within))
                })
            }
        })?;
        if let Face::Windows(card) = &s.face {
            card.show_pictures(pose, s.scale, f32::from(alpha))
        }
        unsafe {
            for (i, w) in wins.iter().enumerate() {
                self.cache[i].as_ref().unwrap().submit(w.0, b, alpha)?;
                if !IsWindowVisible(w.0).as_bool() {
                    // The upper window on top, the lower one right under it.
                    let after = if i == 0 { HWND_TOPMOST } else { wins[0].0 };
                    let _ = SetWindowPos(
                        w.0,
                        Some(after),
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
            }
            // Keep the overlay above the pictures' window.
            let _ = SetWindowPos(
                wins[1].0,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        Ok(moving)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const EDGES: (f32, f32, f32) = (240., 184., 148.);
    #[test]
    fn switching_requires_a_stable_neighbour_and_preserves_the_bridge() {
        let mut p = Phase::Open { tile: 1 };
        assert_eq!(p.step(0., Some(2), false, 0.32, 0.16), None);
        assert_eq!(p.step(0.13, Some(3), false, 0.32, 0.16), None);
        assert_eq!(p.step(0.28, Some(3), false, 0.32, 0.16), None);
        assert_eq!(p.tile(), Some(1));
        assert_eq!(
            p.step(0.30, Some(3), false, 0.32, 0.16),
            Some(Change::Open(3))
        );
        assert_eq!(p.step(0.31, Some(2), false, 0.32, 0.16), None);
        assert_eq!(p.step(0.4, None, true, 0.32, 0.16), None);
        assert_eq!(p, Phase::Open { tile: 3 });
        assert_eq!(p.step(0.6, Some(2), false, 0.32, 0.16), None);
        assert_eq!(p.step(0.7, Some(3), false, 0.32, 0.16), None);
        assert_eq!(p, Phase::Open { tile: 3 });
        assert_eq!(p.step(0.8, None, false, 0.32, 0.32), None);
        assert_eq!(p.step(0.9, Some(1), false, 0.32, 0.32), None);
        assert_eq!(p.step(1.21, Some(1), false, 0.32, 0.32), None);
        assert_eq!(
            p.step(1.23, Some(1), false, 0.32, 0.32),
            Some(Change::Open(1))
        );
        assert_eq!(p.step(2., Some(2), false, 0.32, 0.32), None);
        assert_eq!(p.step(2.02, None, false, 0.32, 0.32), None);
        assert_eq!(p.step(2.26, None, false, 0.32, 0.32), Some(Change::Close));
    }
    #[test]
    fn instant_hover_opens_switches_and_leaves() {
        let mut p = Phase::Idle;
        let delay = 0.32;
        assert_eq!(p.step(0., Some(5), false, delay, 0.), None);
        assert_eq!(p, Phase::Arming { tile: 5, since: 0. });
        // Still waiting at 319 ms, open at 320.
        assert_eq!(p.step(0.319, Some(5), false, delay, 0.), None);
        assert_eq!(
            p.step(0.32, Some(5), false, delay, 0.),
            Some(Change::Open(5))
        );
        assert_eq!(p.tile(), Some(5));
        // A neighbour opens at once. The wait is not served again.
        assert_eq!(
            p.step(0.33, Some(6), false, delay, 0.),
            Some(Change::Open(6))
        );
        assert_eq!(p.step(0.34, Some(6), false, delay, 0.), None);
        // Off the icon and onto the bridge or the card: it stays.
        assert_eq!(p.step(0.4, None, true, delay, 0.), None);
        assert_eq!(p, Phase::Open { tile: 6 });
        // Off everything: 220 ms of grace, then it closes.
        assert_eq!(p.step(1., None, false, delay, 0.), None);
        assert_eq!(p, Phase::Leaving { tile: 6, since: 1. });
        assert_eq!(p.step(1.219, None, false, delay, 0.), None);
        // Back inside the grace keeps it, with nothing reopened.
        assert_eq!(p.step(1.2, None, true, delay, 0.), None);
        assert_eq!(p, Phase::Open { tile: 6 });
        assert_eq!(p.step(2., None, false, delay, 0.), None);
        // Another icon inside the grace switches without a new wait.
        assert_eq!(
            p.step(2.1, Some(4), false, delay, 0.),
            Some(Change::Open(4))
        );
        assert_eq!(p.step(3., None, false, delay, 0.), None);
        assert_eq!(p.step(3.22, None, false, delay, 0.), Some(Change::Close));
        assert_eq!(p, Phase::Idle);
        assert!(!p.active());
        // Passing over an icon without resting on it opens nothing, and
        // moving to another before the delay restarts the wait.
        assert_eq!(p.step(4., Some(1), false, delay, 0.), None);
        assert_eq!(p.step(4.3, Some(2), false, delay, 0.), None);
        assert_eq!(
            p,
            Phase::Arming {
                tile: 2,
                since: 4.3
            }
        );
        assert_eq!(p.step(4.5, None, false, delay, 0.), None);
        assert_eq!(p, Phase::Idle);
        // The delay is the setting's: a longer one waits longer.
        assert_eq!(p.step(5., Some(1), false, 0.9, 0.), None);
        assert_eq!(p.step(5.5, Some(1), false, 0.9, 0.), None);
        assert_eq!(p.step(5.9, Some(1), false, 0.9, 0.), Some(Change::Open(1)));
    }
    #[test]
    fn private_cards_never_expose_the_title_or_image() {
        let mut tile = Tile::sample("Project Inbox — sensitive subject", (1410, 910), false);
        tile.mask(1);
        assert_eq!(tile.facts.title, "Window 2");
        assert_eq!(tile.fallback(), Fallback::Private);
        assert!(tile.source.is_none() && tile.thumbnail.is_none());
    }
    #[test]
    fn one_window_is_240_in_its_own_shape() {
        for (size, picture) in [
            ((1920, 1080), 135.),
            // Taller than 4:3 is held at 4:3. Wider than 21:9 at 21:9.
            ((800, 1200), 180.),
            ((3440, 600), 240. * 9. / 21.),
            ((1600, 1200), 180.),
        ] {
            let l = layout(&[size], EDGES, 1800.);
            assert_eq!((l.edge, l.tiles.len(), l.scroll), (240., 1, 0.));
            let (tile, p) = l.tiles[0];
            assert!(
                (p.w - 240.).abs() < 0.01 && (p.h - picture).abs() < 0.01,
                "{size:?}"
            );
            assert_eq!(l.w, 240. + 12. + 14.);
            assert_eq!(l.h, tile.h + 14.);
            // The picture keeps the window's true shape inside its box.
            let fit = letterbox(size.0, size.1, p);
            assert!((fit.w / fit.h - size.0 as f32 / size.1 as f32).abs() < 0.01);
            assert!(fit.x >= p.x - 0.01 && fit.x + fit.w <= p.x + p.w + 0.01);
            assert!(fit.y >= p.y - 0.01 && fit.y + fit.h <= p.y + p.h + 0.01);
            assert!((fit.x + fit.w / 2. - (p.x + p.w / 2.)).abs() < 0.01)
        }
        // The other sizes keep the same shape of rule.
        assert_eq!(layout(&[(16, 9)], (200., 160., 132.), 1800.).edge, 200.);
        assert_eq!(layout(&[(16, 9)], (288., 216., 168.), 1800.).edge, 288.);
    }
    #[test]
    fn several_windows_shrink_then_scroll() {
        let wide = (1920, 1080);
        let width = |n: f32, edge: f32| n * (edge + 12.) + (n - 1.) * 6. + 14.;
        // Three fit at full size.
        let l = layout(&[wide; 3], EDGES, 1800.);
        assert_eq!((l.edge, l.scroll), (184., 0.));
        assert_eq!(l.w, width(3., 184.));
        // Tiles sit in the order given, newest first, a gap apart.
        for pair in l.tiles.windows(2) {
            assert!((pair[1].0.x - pair[0].0.x - pair[0].0.w - 6.).abs() < 0.01)
        }
        assert!(l.tiles.iter().all(|(t, p)| p.w == 184. && p.x == t.x + 6.));
        // Too many for the room at 184: every tile shrinks to make them fit.
        let room = 1200.;
        let l = layout(&[wide; 7], EDGES, room);
        assert!(l.edge < 184. && l.edge >= 148., "{}", l.edge);
        assert_eq!(l.scroll, 0.);
        assert!((l.w - room).abs() < 0.5 && l.w <= room + 0.01);
        // At 148 they stop shrinking and the row scrolls instead.
        let l = layout(&[wide; 12], EDGES, room);
        assert_eq!(l.edge, 148.);
        assert!((l.scroll - (width(12., 148.) - room)).abs() < 0.01 && l.scroll > 0.);
        assert_eq!(l.w, room);
        // The boundary: one more window than fits at 148 is what scrolls.
        let fits = ((room - 14. + 6.) / (148. + 12. + 6.)).floor() as usize;
        assert_eq!(layout(&vec![wide; fits], EDGES, room).scroll, 0.);
        assert!(layout(&vec![wide; fits + 1], EDGES, room).scroll > 0.);
        // No windows still lays out one empty tile and never divides by zero.
        assert!(layout(&[], EDGES, room).w.is_finite());
        // A card scrolled to its end shows its last tile inside the card.
        let mut card = Card::new(
            "App".into(),
            None,
            (0..12)
                .map(|i| Tile::sample(&i.to_string(), wide, false))
                .collect(),
            EDGES,
            room,
        );
        card.scroll = card.layout.scroll;
        let (last, _) = card.tile(11);
        assert!((last.x + last.w - (room - 7.)).abs() < 0.01);
        assert_eq!(card.hit(last.x + 20., last.y + 60.), Some(Spot::Tile(11)));
        let close = card.close(11);
        assert_eq!(
            card.hit(close.x + 10., close.y + 10.),
            Some(Spot::Close(11))
        );
        assert_eq!(card.hit(3., 3.), None)
    }
    /// From one icon to the next the panel is one body: it keeps its foot,
    /// goes one way, and its window holds it and its tip all along.
    #[test]
    fn a_card_travels_as_one_body() {
        let work = RECT {
            right: 1920,
            bottom: 1080,
            ..Default::default()
        };
        let shown = |sizes: &[(i32, i32)], left: i32, icon: f32| {
            let tiles = sizes.iter().map(|s| Tile::sample("One", *s, false));
            let card = Card::new("App".into(), None, tiles.collect(), EDGES, 1800.);
            let (w, h) = (card.layout.w as i32, card.layout.h as i32);
            Shown {
                face: Face::Windows(card),
                tile: 0,
                place: RECT {
                    left,
                    top: 900 - h,
                    right: left + w,
                    bottom: 900,
                },
                scale: 1.,
                icon: (icon, 910.),
                closing: false,
                work,
                from: None,
                fresh: true,
            }
        };
        let old = shown(&[(1600, 1000)], 400, 533.);
        let mut new = shown(&[(1600, 1000); 3], 380, 690.);
        assert_eq!(new.bounds(0.).bottom, 906);
        new.from = Some(old.rest());
        let (mut width, mut icon) = (0., 0.);
        for step in (0..=10).rev() {
            let t = step as f32 / 10.;
            let (b, p) = (new.bounds(t), new.panel(t));
            let pose = new.pose(b, 1., t);
            assert_eq!(p.bottom, 900.);
            assert!(p.right - p.left >= width && p.icon >= icon);
            (width, icon) = (p.right - p.left, p.icon);
            let (x, y) = pose.root();
            assert!((y - (906 - b.top) as f32).abs() < 0.01, "{y}");
            assert!((x + b.left as f32 - p.icon).abs() < 0.01);
            assert!(pose.panel.x >= 0. && pose.panel.y >= 0.);
            assert!(pose.panel.x + pose.panel.w <= (b.right - b.left) as f32 + 0.01)
        }
        let b = new.bounds(0.);
        let rest = Pose::of(new.face.size(), 0., 0., 310.);
        let end = new.pose(b, 1., 0.);
        assert_eq!((end.icon, end.grown, end.ink), (310., 1., 1.));
        assert!((end.panel.w - rest.panel.w).abs() < 1.);
        assert_eq!(new.pose(b, 1., 1.).ink, 0.);
        // It grows from the tip that touches the icon.
        let small = Pose { grown: 0., ..rest };
        let far = small.now(rest.panel);
        let foot = far.y + far.h;
        assert!(far.w < rest.panel.w && foot > rest.panel.h - 1.);
        assert_eq!(rest.now(rest.panel), rest.panel)
    }
    /// A window keeps its own shape, and the corner that closes it is large
    /// enough for any hand.
    #[test]
    fn pictures_keep_their_shape_and_the_close_corner_is_large() {
        let tiles = [(1600, 1000), (600, 1200)].map(|s| Tile::sample("One", s, false));
        let card = Card::new("App".into(), None, tiles.into(), EDGES, 1800.);
        let (whole, tall) = (card.picture(0), card.picture(1));
        assert_eq!(whole, card.tile(0).1);
        assert!((tall.w / tall.h - 0.5).abs() < 0.001 && tall.h == whole.h);
        for i in 0..2 {
            let (tile, corner) = (card.tile(i).0, card.corner(i));
            assert!(corner.w >= 28. && corner.h >= 28.);
            assert_eq!(corner.x + corner.w, tile.x + tile.w);
            let close = card.close(i);
            for (x, y) in [
                (corner.x + 0.5, corner.y + 0.5),
                (corner.x + corner.w - 0.5, corner.y + 0.5),
                (close.x + 0.5, close.y + close.h - 0.5),
            ] {
                assert_eq!(card.hit(x, y), Some(Spot::Close(i)))
            }
            assert_eq!(
                card.hit(corner.x + 5., corner.y + corner.h + 2.),
                Some(Spot::Tile(i))
            )
        }
    }
    #[test]
    fn a_picture_past_the_edge_shows_the_part_that_is_on_the_card() {
        let r = |x, w| Rect {
            x,
            y: 10.,
            w,
            h: 50.,
        };
        assert_eq!(common(r(-40., 100.), r(5., 300.)), Some(r(5., 55.)));
        assert_eq!(common(r(20., 100.), r(5., 300.)), Some(r(20., 100.)));
        assert_eq!(common(r(400., 100.), r(5., 300.)), None)
    }
    #[test]
    fn the_bridge_joins_icon_and_card() {
        let card = Rect {
            x: 400.,
            y: 600.,
            w: 266.,
            h: 190.,
        };
        let icon = (533., 820.);
        let quad = bridge(icon, card);
        // It leaves the card's foot and narrows to the icon.
        assert_eq!((quad[0].1, quad[1].1), (790., 790.));
        assert_eq!((quad[2], quad[3]), ((537., 820.), (529., 820.)));
        assert!(quad[0].0 >= card.x + 14. && quad[1].0 <= card.x + card.w - 14.);
        assert!(quad[1].0 - quad[0].0 <= 192.01);
        // Straight up from the icon is inside all the way.
        for y in [790., 800., 810., 820.] {
            assert!(in_bridge((533., y), &quad), "{y}")
        }
        // Wide of it near the icon is outside. Near the card it is inside.
        assert!(!in_bridge((600., 818.), &quad));
        assert!(in_bridge((600., 792.), &quad));
        // Beside the card, above its foot and below the icon are outside.
        assert!(!in_bridge((300., 800.), &quad));
        assert!(!in_bridge((533., 780.), &quad));
        assert!(!in_bridge((533., 830.), &quad));
        // An icon near the card's end still gets a bridge that stays on it.
        let quad = bridge((410., 820.), card);
        assert!(quad[0].0 >= 414. && quad[0].0 <= quad[1].0);
        // A card pushed in from the screen edge, off to one side of its icon.
        let quad = bridge((380., 820.), card);
        assert!(quad[0].0 == 414. && in_bridge((384., 819.), &quad))
    }
    #[test]
    fn windows_without_a_surface_fall_back() {
        assert_eq!(fallback(false, false, Some((1280, 720))), Fallback::Live);
        assert_eq!(
            fallback(true, false, Some((1280, 720))),
            Fallback::Minimized
        );
        assert_eq!(fallback(true, true, None), Fallback::Minimized);
        assert_eq!(fallback(false, true, Some((1280, 720))), Fallback::Hidden);
        assert_eq!(fallback(false, false, None), Fallback::Unavailable);
        assert_eq!(fallback(false, false, Some((0, 0))), Fallback::Unavailable);
        assert_eq!(Fallback::Minimized.label(), "Minimized");
        assert!(Fallback::Live.label().is_empty());
        // A minimized window still gets a tile, sized like its neighbours,
        // and the card draws its icon and badge without a thumbnail.
        let (r, bounds) = headless(600, 260).unwrap();
        let card = Card::new(
            "Notes".into(),
            None,
            vec![
                Tile::sample("Draft", (1280, 720), false),
                Tile::sample("Archive", (1280, 720), true),
            ],
            EDGES,
            1800.,
        );
        assert_eq!(card.tiles[1].fallback(), Fallback::Minimized);
        assert_eq!(card.layout.tiles[0].1.w, card.layout.tiles[1].1.w);
        let mut cache = None;
        for look in [Material::PureObsidian, Material::LightLiquidGlass] {
            let skin = Palette::of(
                Look {
                    material: look,
                    ..Default::default()
                },
                true,
            )
            .lifted();
            r.frame(&mut cache, bounds, 1., |c| {
                let pose = Pose::rest(&card, 10., 10., 90.);
                card.draw_base(c, skin, pose);
                card.draw_over(c, skin, pose, None)
            })
            .unwrap()
        }
    }
    /// A preview only ever acts on a window the shell found for that app,
    /// checked again at the moment of use. Handles that are stale, belong
    /// to another process or to the shell itself give no tile at all.
    #[test]
    fn untrusted_windows_are_refused() {
        let own = window().unwrap();
        let pid = unsafe { GetCurrentProcessId() };
        let mut previews = Previews::default();
        let work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let untrusted = [
            (0usize, 0u32),
            (0xdead_beef, pid.wrapping_add(7)),
            (own.0 .0 as usize, pid),
            (own.0 .0 as usize, pid.wrapping_add(1)),
        ];
        let opened = previews
            .show(
                4,
                "App".into(),
                None,
                &untrusted,
                (900., 1000.),
                work,
                1.,
                EDGES,
                false,
            )
            .unwrap();
        assert!(!opened && !previews.open() && previews.tile().is_none());
        for (raw, owner) in untrusted {
            assert!(!apps::window_ok(raw, owner));
            assert!(!apps::focus_window(raw, owner) && !apps::close_window(raw, owner))
        }
        assert!(unsafe { IsWindow(Some(own.0)) }.as_bool());
        // Nothing was left registered or shown.
        previews.release();
        assert!(previews.wins.is_none() && !previews.inside(900, 900))
    }
}
