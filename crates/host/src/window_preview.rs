//! Live previews of an app's open windows, shown above its dock icon.
//!
//! The pictures are DWM thumbnails: the compositor scales the window's own
//! surface into a rectangle of the card. This process never reads a pixel
//! of another app. Two windows make the card. The lower one holds the panel
//! and the thumbnails. The upper one is drawn over them with the rounded
//! corners, rings, titles and the close button a thumbnail cannot have.
use super::*;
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
/// The plate under a chosen tile: its share of ink, then of the accent.
const PLATE: (f32, f32) = (0.055, 0.1);
const RADIUS: f32 = 14.;
/// Muted rose of the close button.
const ROSE: u32 = 0xe87c86;
/// Space kept between the card and the edges of the screen.
const MARGIN: f32 = 12.;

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
    #[cfg(test)]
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
    let tile_h = TOP + TITLE + picture + SIDE;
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
}
/// Paints a picture into tile `usize` where a still has no compositor.
pub type StandIn<'a> = &'a dyn Fn(&Canvas, usize, Rect);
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
    /// The box of what the keyboard is on.
    pub fn ring(&self) -> Option<crate::access::Ring> {
        let r = match self.hover.filter(|_| self.keyed)? {
            Spot::Tile(i) => self.tile(i).0,
            Spot::Close(i) => self.close(i),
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
            x: tile.x + tile.w - SIDE - 20.,
            y: tile.y + HEAD - 10.,
            w: 20.,
            h: 20.,
        }
    }
    fn chosen(&self, i: usize) -> bool {
        matches!(self.hover, Some(Spot::Tile(k) | Spot::Close(k)) if k == i)
    }
    /// The card's panel at a height, as one flat colour, with the plate of a
    /// chosen tile on it. Both layers use it: the upper one cuts a picture's
    /// square corners back with the colour the lower one has there.
    fn ground(&self, skin: Palette, y: f32, chosen: bool) -> u32 {
        let panel = mix(skin.raised, skin.base, y / self.layout.h);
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
            if self.close(i).contains(x, y) {
                Some(Spot::Close(i))
            } else if self.tile(i).0.contains(x, y) {
                Some(Spot::Tile(i))
            } else {
                None
            }
        })
    }
    /// The panel and everything under the pictures.
    pub fn draw_base(&self, c: &Canvas, skin: Palette, x: f32, y: f32) {
        c.local(x, y, 1., || {
            c.sheet(0., 0., self.layout.w, self.layout.h, RADIUS, skin, 14.);
            let _ink = c.pale_scope(skin.light);
            c.clip(
                PAD - 2.,
                0.,
                self.layout.w - 2. * PAD + 4.,
                self.layout.h,
                || {
                    for i in 0..self.tiles.len() {
                        let (tile, picture) = self.tile(i);
                        if self.chosen(i) {
                            let (x, y, w, h) = (tile.x, tile.y, tile.w, tile.h);
                            if !skin.focus {
                                c.fill(x, y, w, h, 10., skin.widget_accent, PLATE.1)
                            }
                            c.fill(x, y, w, h, 10., WHITE, PLATE.0)
                        }
                        // A well under the picture: the bars of a letterboxed
                        // window, and the whole tile of one with no surface.
                        let state = self.tiles[i].fallback();
                        let well = if skin.light {
                            0xeff0f2
                        } else {
                            mix(skin.base, 0xffffff, if skin.focus { 0.045 } else { 0.065 })
                        };
                        c.inked(false, || {
                            c.fill(
                                picture.x,
                                picture.y,
                                picture.w,
                                picture.h,
                                7.,
                                if state == Fallback::Live {
                                    0x060607
                                } else {
                                    well
                                },
                                1.,
                            )
                        });
                        if state != Fallback::Live {
                            let s = (picture.h * 0.4).min(44.);
                            let (ix, iy) = (
                                picture.x + (picture.w - s) / 2.,
                                picture.y + (picture.h - s) / 2. - 9.,
                            );
                            match &self.icon {
                                Some(icon) => c.image_arc(icon, ix, iy, s, s),
                                None => c.widget_icon(Glyph::Window, ix, iy, s, skin, false),
                            }
                            let label = state.label();
                            let w = c.measure(label, 10.5, 1) + 16.;
                            let (bx, by) = (picture.x + (picture.w - w) / 2., iy + s + 6.);
                            if state != Fallback::Private {
                                c.fill(bx, by, w, 17., c.pill(17.), WHITE, 0.08);
                            }
                            c.text_center(label, bx, by + 8.5, w, 10.5, 1, LIGHT)
                        }
                    }
                },
            )
        })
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
        c.ring(x - 0.25, y - 0.25, w + 0.5, h + 0.5, 7.25, ink, alpha, 1.5)
    }
    /// What goes over the pictures: rounded corners, rings, titles and the
    /// close button. `stand_in` paints a picture where a still has no
    /// compositor to do it.
    pub fn draw_over(&self, c: &Canvas, skin: Palette, x: f32, y: f32, stand_in: Option<StandIn>) {
        c.local(x, y, 1., || {
            c.clip(
                PAD - 2.,
                0.,
                self.layout.w - 2. * PAD + 4.,
                self.layout.h,
                || {
                    for (i, t) in self.tiles.iter().enumerate() {
                        let (tile, picture) = self.tile(i);
                        let on_tile = self.chosen(i);
                        if t.fallback() == Fallback::Live {
                            let (top, foot) = (picture.y, picture.y + picture.h);
                            let back = |y| self.ground(skin, y, on_tile);
                            c.inked(false, || match stand_in {
                                // A still has one layer and no compositor:
                                // paint the picture where the hole would
                                // be, then round its corners with the
                                // panel's colour.
                                Some(paint) => {
                                    let (sw, sh) = t.source.unwrap_or((16, 10));
                                    paint(c, i, letterbox(sw, sh, picture));
                                    c.ring(
                                        picture.x - 1.5,
                                        picture.y - 1.5,
                                        picture.w + 3.,
                                        picture.h + 3.,
                                        8.5,
                                        back((top + foot) / 2.),
                                        1.,
                                        3.,
                                    )
                                }
                                None => {
                                    // Only the corners outlast the hole. The
                                    // panel is darker at the lower two.
                                    let half = picture.h / 2.;
                                    let (x, w) = (picture.x, picture.w);
                                    c.fill(x, top, w, half, 0., back(top), 1.);
                                    c.fill(x, top + half, w, half, 0., back(foot), 1.);
                                    if let Some(hole) =
                                        c.round(picture.x, picture.y, picture.w, picture.h, 7.)
                                    {
                                        c.punch(&hole)
                                    }
                                }
                            })
                        }
                        let _ink = c.pale_scope(skin.light);
                        c.ring(
                            picture.x + 0.5,
                            picture.y + 0.5,
                            picture.w - 1.,
                            picture.h - 1.,
                            6.5,
                            WHITE,
                            0.11,
                            1.,
                        );
                        if on_tile {
                            Self::choose(c, skin, tile, picture)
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
                        // The chosen window's title leads. The rest step back.
                        let quiet = self.hover.is_some() && !on_tile && !skin.contrast;
                        c.fade(if quiet { 0.74 } else { 1. }, || {
                            c.text(
                                title,
                                tile.x + SIDE + 22.,
                                ty,
                                tile.w - 2. * SIDE - if on_tile { 46. } else { 22. },
                                12.,
                                1,
                                WHITE,
                            )
                        });
                        // The close button shows on the tile under the pointer.
                        if on_tile {
                            let b = self.close(i);
                            let hot = self.hover == Some(Spot::Close(i));
                            let radius = c.pill(b.h);
                            let fill = if hot { ROSE } else { WHITE };
                            c.fill(
                                b.x,
                                b.y,
                                b.w,
                                b.h,
                                radius,
                                fill,
                                if hot { 0.24 } else { 0.08 },
                            );
                            // At rest it is only a face. The edge comes with
                            // the pointer, and with increased contrast.
                            if hot || skin.contrast {
                                c.ring(
                                    b.x + 0.5,
                                    b.y + 0.5,
                                    b.w - 1.,
                                    b.h - 1.,
                                    radius - 0.5,
                                    fill,
                                    0.52,
                                    1.,
                                )
                            }
                            c.glyph(
                                Glyph::Close,
                                b.x + 4.,
                                b.y + 4.,
                                12.,
                                if !hot {
                                    LIGHT
                                } else if skin.light {
                                    0x982432
                                } else {
                                    0xffd5d9
                                },
                            )
                        }
                    }
                },
            )
        })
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
    card: Card,
    tile: usize,
    /// Card position on screen, in pixels, and the scale it is drawn at.
    place: RECT,
    scale: f32,
    /// Top centre of the icon on screen, in pixels.
    icon: (f32, f32),
    closing: bool,
}
pub struct Previews {
    pub phase: Phase,
    pub private: bool,
    wins: Option<[Window; 2]>,
    cache: [Option<Cache>; 2],
    shown: Option<Shown>,
    reveal: Spring,
    dirty: bool,
}
impl Default for Previews {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            private: false,
            wins: None,
            cache: Default::default(),
            shown: None,
            reveal: Spring::default(),
            dirty: false,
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
fn window() -> Result<Window> {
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
fn thumbnail(dest: HWND, raw: usize) -> Option<(isize, (i32, i32))> {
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
        self.shown.as_ref().map_or((0, 0), |s| {
            (
                s.card
                    .tiles
                    .iter()
                    .filter(|t| t.thumbnail.is_some())
                    .count(),
                s.card.tiles.len(),
            )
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
        self.shown
            .as_ref()
            .filter(|s| !s.closing)
            .map(|s| (&s.card, s.place, s.scale))
    }
    pub fn hwnd(&self) -> Option<HWND> {
        self.wins.as_ref().map(|w| w[1].0)
    }
    /// Put the keyboard on a tile, or on the close button of one.
    pub fn choose(&mut self, spot: Option<Spot>) {
        if let Some(s) = &mut self.shown {
            (s.card.hover, s.card.keyed) = (spot, spot.is_some());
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
        if self.wins.is_none() {
            // The lower window first, so the upper one is created above it.
            self.wins = Some([window()?, window()?])
        }
        let base = self.wins.as_ref().unwrap()[0].0;
        // Drop the previous card's thumbnails before registering new ones.
        let was_open = self.shown.take().is_some_and(|s| !s.closing);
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
        let (w, h) = (
            (card.layout.w * scale).round() as i32,
            (card.layout.h * scale).round() as i32,
        );
        let left = ((anchor.0 - w as f32 / 2.).round() as i32).clamp(
            work.left + (MARGIN * scale) as i32,
            (work.right - (MARGIN * scale) as i32 - w).max(work.left),
        );
        let bottom = (anchor.1 - 10. * scale).round() as i32;
        let top = (bottom - h).max(work.top);
        self.shown = Some(Shown {
            card,
            tile,
            place: RECT {
                left,
                top,
                right: left + w,
                bottom: top + h,
            },
            scale,
            icon: anchor,
            closing: false,
        });
        // A sideways switch swaps the card in place. A first open fades in.
        if !was_open {
            self.reveal = Spring::default()
        }
        self.dirty = true;
        Ok(true)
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
        self.dirty = false;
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
            s.card.hit(
                (x - s.place.left) as f32 / s.scale,
                (y - s.place.top) as f32 / s.scale,
            )
        });
        if s.card.hover != spot {
            (s.card.hover, s.card.keyed) = (spot, false);
            self.dirty = true
        }
        spot
    }
    pub fn scroll(&mut self, notches: f32) {
        if let Some(s) = &mut self.shown {
            let to = (s.card.scroll - notches * 72.).clamp(0., s.card.layout.scroll);
            if to != s.card.scroll {
                s.card.scroll = to;
                self.dirty = true
            }
        }
    }
    /// The window behind a spot, for a click.
    pub fn target(&self, spot: Spot) -> Option<(usize, u32)> {
        let (Spot::Tile(i) | Spot::Close(i)) = spot;
        self.shown
            .as_ref()?
            .card
            .tiles
            .get(i)
            .map(|t| (t.raw, t.pid))
    }
    /// Draw and place the card. Returns whether it is still moving.
    pub fn paint(
        &mut self,
        renderer: &Renderer,
        skin: Palette,
        dt: f32,
        instant: bool,
    ) -> Result<bool> {
        let Some(s) = self.shown.as_ref() else {
            return Ok(false);
        };
        let Some(wins) = self.wins.as_ref() else {
            return Ok(false);
        };
        // The card has no blur of its own behind it, so a glass skin is
        // drawn thick enough to carry its titles.
        let skin = Palette {
            alpha: if skin.glass {
                skin.alpha.max(0.92)
            } else {
                skin.alpha
            },
            ..skin
        };
        let moving = self.reveal.fade(!s.closing, FADE_IN, FADE_OUT, dt, instant);
        if s.closing && !moving {
            self.finish();
            return Ok(false);
        }
        self.dirty = false;
        let t = self.reveal.x;
        // The card rises six pixels into place as it fades in.
        let rise = (6. * s.scale * (1. - t)).round() as i32;
        let b = RECT {
            top: s.place.top + rise,
            bottom: s.place.bottom + rise,
            ..s.place
        };
        let alpha = (255. * t).round() as u8;
        let card = &s.card;
        renderer.frame(&mut self.cache[0], b, s.scale, |c| {
            card.draw_base(c, skin, 0., 0.)
        })?;
        renderer.frame(&mut self.cache[1], b, s.scale, |c| {
            card.draw_over(c, skin, 0., 0., None);
            if let Some(ring) = card.ring() {
                let (w, h) = (card.layout.w, card.layout.h);
                let within = crate::access::Ring { x: 0., y: 0., w, h };
                crate::access::draw_ring(c, skin, skin.widget_accent, ring, Some(within))
            }
        })?;
        unsafe {
            for (i, tile) in card.tiles.iter().enumerate() {
                let Some(thumb) = tile.thumbnail else {
                    continue;
                };
                let (_, picture) = card.tile(i);
                let (sw, sh) = tile.source.unwrap_or((16, 10));
                let fit = letterbox(sw, sh, picture);
                let px = |v: f32| (v * s.scale).round() as i32;
                // A picture that has scrolled partly off the card is hidden
                // whole: a thumbnail cannot be clipped to the card.
                let visible = fit.x >= PAD - 1. && fit.x + fit.w <= card.layout.w - PAD + 1.;
                let _ = DwmUpdateThumbnailProperties(
                    thumb,
                    &DWM_THUMBNAIL_PROPERTIES {
                        dwFlags: DWM_TNP_RECTDESTINATION
                            | DWM_TNP_OPACITY
                            | DWM_TNP_VISIBLE
                            | DWM_TNP_SOURCECLIENTAREAONLY,
                        rcDestination: RECT {
                            left: px(fit.x),
                            top: px(fit.y),
                            right: px(fit.x + fit.w),
                            bottom: px(fit.y + fit.h),
                        },
                        opacity: alpha,
                        fVisible: visible.into(),
                        fSourceClientAreaOnly: false.into(),
                        ..Default::default()
                    },
                );
            }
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
                card.draw_base(c, skin, 10., 10.);
                card.draw_over(c, skin, 10., 10., None)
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
