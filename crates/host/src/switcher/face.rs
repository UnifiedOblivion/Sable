//! What the window switcher looks like: where everything stands on its panel,
//! and how one frame of it is drawn.
//!
//! The compositor lays a window's picture over all that is drawn here, and it
//! cannot round a corner. So a picture is mounted: it lies on a mat that is a
//! little larger, and the mat has the rounded edge and the accent. Nothing
//! that has to be seen is drawn inside `Slot::picture`.
use super::Entry;
use crate::window_preview::{Fallback, Rect};
use platform_win::{
    accent::contrast,
    preferences::{Preferences, PreviewSize, SwitcherLayout},
};
use render::{
    concentric, mix, Canvas, Cut, Glyph, Line, Lozenge, Palette, Tone, INK, LIGHT, MENU_CARD,
    TABULAR, WHITE,
};
use std::borrow::Cow;

/// Room for the panel's shadow. It is a part of the layout on every side, so
/// the panel stands in the middle of its window.
const SHADOW: f32 = 28.;
/// From the panel's edge to its cards, and from one card to the next.
const PAD: f32 = 8.;
const GAP: f32 = 4.;
/// On a card: the row of its title, the space beside and below its picture,
/// and how much of that the mat takes.
const HEAD: f32 = 36.;
const SIDE: f32 = 11.;
const MAT: f32 = 3.;
/// The line with the keys and the position, and the space above it.
const FOOT: f32 = 34.;
const UNDER: f32 = 6.;
/// From the panel's edge to the words in the foot: where the mats begin.
const INSET: f32 = PAD + SIDE - MAT;
/// The most windows on one page, and so the most live pictures at a time.
const MOST: usize = 12;
/// The height of the tallest row of a list. Every card is taller.
const TALLEST_ROW: f32 = 56.;
/// The narrowest panel, and the panel that has no window to show.
const NARROW: f32 = 232.;
const EMPTY: (f32, f32) = (280., 84.);
/// No display has less room than this.
const LEAST_ROOM: (f32, f32) = (320., 200.);
/// The height of a tag, and the size of what it says.
const TAG: (f32, f32) = (20., 11.);

/// The field that is typed in: the most and the least of its width with a
/// track beside it, its height, and where its words begin.
const FIELD: (f32, f32) = (240., 132.);
const FIELD_H: f32 = 24.;
const TYPED: f32 = 26.;
/// From the field to what stands beside it.
const APART: f32 = 12.;
/// Two arrows with what is between them and the count, and the track that
/// goes between the arrows, with its own space.
const ARROWS: f32 = 40.;
const TRACK: f32 = 40.;
const TRACK_GAP: f32 = 4.;

const NONE: &str = "No other open windows";
/// The keys, as much of them as the foot has room for.
const KEYS: &[&str] = &[
    "Release Alt to switch · Space to find · Arrows to move · Esc to cancel",
    "Release Alt to switch · Space to find · Esc cancels",
    "Release Alt to switch · Esc cancels",
];
/// What the empty field asks for. Private windows have no title to find.
const ASK: &[&str] = &["Find an app or title", "App or title", "Find"];
const ASK_APP: &[&str] = &["Find an app", "Find"];
/// The keys beside the field: with several matches, with one or nothing
/// typed yet, and with none.
const SEVERAL: &[&str] = &[
    "Release Alt to switch · Tab for next match",
    "Release Alt to switch",
];
const ONE: &[&str] = &["Release Alt to switch"];
const NO_MATCH: &[&str] = &["Release Alt to cancel"];
const NO_MATCHES: &str = "No matches";

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Slot {
    /// The card or the row of one window.
    pub hit: Rect,
    /// Where its live picture goes. None in a list and where it is private.
    pub picture: Option<Rect>,
}
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Layout {
    pub w: f32,
    pub h: f32,
    pub columns: usize,
    /// The places of the first page. Every other page uses the same ones, and
    /// the last may leave some of them empty.
    pub slots: Vec<Slot>,
}

/// Equal places in columns and rows.
struct Places {
    columns: usize,
    rows: usize,
    w: f32,
    h: f32,
    gap: f32,
}

/// Lay the panel out for `count` windows in a work area of this size.
pub(super) fn layout(count: usize, room: (f32, f32), prefs: &Preferences) -> Layout {
    let most = |room: f32, least: f32| {
        let room = room.max(least);
        (room * 0.94).min(room - 2. * SHADOW).floor()
    };
    let most = (most(room.0, LEAST_ROOM.0), most(room.1, LEAST_ROOM.1));
    if count == 0 {
        return Layout {
            w: EMPTY.0.min(most.0) + 2. * SHADOW,
            h: EMPTY.1 + 2. * SHADOW,
            columns: 1,
            slots: vec![],
        };
    }
    let space = (most.0 - 2. * PAD, most.1 - PAD - UNDER - FOOT);
    let private = prefs.switcher_private || prefs.preview_private;
    let (n, size) = (count.min(MOST), prefs.switcher_size);
    let cards = match prefs.switcher_layout {
        SwitcherLayout::List => None,
        kind => cards(n, space, size, private, kind == SwitcherLayout::Strip),
    };
    // Where not even one card fits, rows still do.
    let pictures = cards.is_some() && !private;
    let p = cards.unwrap_or_else(|| rows(n, space, size));
    let span = |n: usize, each: f32| n as f32 * (each + p.gap) - p.gap;
    let (wide, high) = (span(p.columns, p.w), span(p.rows, p.h));
    let panel = (wide + 2. * PAD).max(NARROW).min(most.0);
    let left = SHADOW + ((panel - wide) / 2.).floor();
    let slots = (0..n.min(p.columns * p.rows))
        .map(|i| {
            let hit = Rect {
                x: left + (i % p.columns) as f32 * (p.w + p.gap),
                y: SHADOW + PAD + (i / p.columns) as f32 * (p.h + p.gap),
                w: p.w,
                h: p.h,
            };
            let picture = pictures.then_some(Rect {
                x: hit.x + SIDE,
                y: hit.y + HEAD,
                w: hit.w - 2. * SIDE,
                h: hit.h - HEAD - SIDE,
            });
            Slot { hit, picture }
        })
        .collect();
    Layout {
        w: panel + 2. * SHADOW,
        h: PAD + high + UNDER + FOOT + 2. * SHADOW,
        columns: p.columns,
        slots,
    }
}
/// The largest cards that show all of `n` windows at once. Where the smallest
/// of the chosen size still do not, as many of those as fit make a page.
fn cards(
    n: usize,
    space: (f32, f32),
    size: PreviewSize,
    private: bool,
    strip: bool,
) -> Option<Places> {
    // The width asked for, the least this size shrinks to so that all fit,
    // and the least that is a card at all.
    let (want, least, floor) = match (private, size) {
        (false, PreviewSize::Compact) => (198., 158., 154.),
        (false, PreviewSize::Standard) => (254., 198., 154.),
        (false, PreviewSize::Large) => (326., 254., 154.),
        (true, PreviewSize::Compact) => (112., 112., 96.),
        (true, PreviewSize::Standard) => (136., 136., 96.),
        (true, PreviewSize::Large) => (164., 164., 96.),
    };
    // One row while the eye takes it in at once, then even blocks.
    let ideal = match n {
        _ if strip => n,
        _ if private => {
            if n > 6 {
                n.div_ceil(2)
            } else {
                n
            }
        }
        0..=4 => n,
        5 | 6 => 3,
        9 | 10 => 5,
        _ => 4,
    };
    let fit = |space: f32, each: f32| ((space + GAP) / (each + GAP)) as usize;
    let mut w: f32 = want;
    loop {
        let h = tall(w, private);
        let across = fit(space.0, w).min(n);
        let down = fit(space.1, h).min(if strip { 1 } else { MOST });
        let all = (1..=across)
            .filter(|columns| n.div_ceil(*columns) <= down)
            .min_by_key(|columns| columns.abs_diff(ideal));
        let found = match all {
            Some(columns) => Some((columns, n.div_ceil(columns))),
            None => (w <= least && across * down > 0).then_some((across, down)),
        };
        if let Some((columns, rows)) = found {
            return Some(Places {
                columns,
                rows,
                w,
                h,
                gap: GAP,
            });
        }
        if w <= floor {
            return None;
        }
        w = (w - 4.).max(floor)
    }
}
/// The height of a card. A picture has the shape of most displays. A private
/// card has the app's icon in its place and two short lines under it.
fn tall(w: f32, private: bool) -> f32 {
    if private {
        emblem(w) + 66.
    } else {
        HEAD + ((w - 2. * SIDE) * 0.625).round() + SIDE
    }
}
/// The icon on a private card, at a size icons are made in.
fn emblem(w: f32) -> f32 {
    (w * 0.35 / 8.).round() * 8.
}
fn rows(n: usize, space: (f32, f32), size: PreviewSize) -> Places {
    let (w, h) = match size {
        PreviewSize::Compact => (480f32, 36.),
        PreviewSize::Standard => (580., 44.),
        PreviewSize::Large => (680., TALLEST_ROW),
    };
    Places {
        columns: 1,
        rows: n.min(((space.1 / h) as usize).max(1)),
        w: w.min(space.0),
        h,
        // They touch, so the pointer is always on one of them.
        gap: 0.,
    }
}
fn is_row(slot: &Slot) -> bool {
    slot.picture.is_none() && slot.hit.h <= TALLEST_ROW
}
/// The panel in its window.
fn panel(layout: &Layout) -> Rect {
    Rect {
        x: SHADOW,
        y: SHADOW,
        w: layout.w - 2. * SHADOW,
        h: layout.h - 2. * SHADOW,
    }
}
/// The part of a track that stands for the page shown: where it starts and
/// how long it is. It touches the end on the last page.
fn thumb(first: usize, page: usize, count: usize, track: f32) -> (f32, f32) {
    let page = page.max(1);
    let long = (track * page as f32 / count.max(1) as f32).clamp(track.min(8.), track);
    let last = count.saturating_sub(1) / page * page;
    let way = first.min(last) as f32 / last.max(1) as f32;
    ((track - long) * way, long)
}

/// A window as it is drawn.
struct Seen<'a> {
    entry: &'a Entry,
    /// Its number among all of them, from one.
    n: usize,
    chosen: bool,
    live: bool,
}
impl Seen<'_> {
    /// What a window is called, and what else tells it from its neighbours:
    /// its app, or its number where it has no title or may not show it.
    fn names(&self) -> (Cow<'_, str>, Option<Cow<'_, str>>) {
        self.entry.names(self.n)
    }
    /// The chosen name leads and the others step back.
    fn lead(&self, skin: Palette) -> f32 {
        if self.chosen || skin.contrast {
            1.
        } else {
            0.76
        }
    }
    fn icon(&self, c: &Canvas, skin: Palette, x: f32, y: f32, s: f32) {
        let (x, y) = (c.snap(x), c.snap(y));
        match &self.entry.icon {
            Some(icon) => c.icon_fitted(icon, x, y, s, false),
            None => c.widget_icon(Glyph::Window, x, y, s, skin, false),
        }
    }
}

/// Draw one frame. `selected` and `first` count all windows, `live` the slots.
/// `find` is there while a window is being found: what is typed, and how many
/// of `entries` match it. `entries` still are all of them.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    c: &Canvas,
    skin: Palette,
    layout: &Layout,
    entries: &[Entry],
    selected: usize,
    first: usize,
    live: &[bool],
    find: Option<(&str, usize)>,
) {
    let body = panel(layout);
    // The sheet comes first. It is kept from frame to frame while only the
    // choice moves, so holding Tab does not light it again.
    c.menu_card((body.x, body.y, body.w, body.h, MENU_CARD), skin);
    let _ink = c.pale_scope(skin.light);
    if entries.is_empty() || layout.slots.is_empty() {
        let mid = body.y + body.h / 2.;
        return c.text_center(NONE, body.x, mid, body.w, 13.5, 1, WHITE);
    }
    let shown = entries.iter().enumerate().skip(first);
    let shown = || shown.clone().zip(&layout.slots);
    // Where nothing matches, letting go of Alt chooses no window. None may
    // look as if it did.
    let lost = matches!(find, Some((typed, 0)) if !typed.is_empty());
    let chosen = |i: usize| i == selected && !lost;
    // The plate casts a shadow, so it lies under all the windows.
    for ((i, _), slot) in shown() {
        if chosen(i) {
            plate(c, skin, slot)
        }
    }
    for (place, ((i, entry), slot)) in shown().enumerate() {
        let seen = Seen {
            entry,
            n: i + 1,
            chosen: chosen(i),
            live: live.get(place).copied().unwrap_or(false),
        };
        match slot.picture {
            Some(picture) => card(c, skin, slot.hit, picture, &seen),
            None if is_row(slot) => row(c, skin, slot.hit, &seen),
            None => private_card(c, skin, slot.hit, &seen),
        }
    }
    foot(c, skin, layout, entries, selected, first, find)
}

/// The corner of a plate, inside the panel's own.
fn round(c: &Canvas, h: f32) -> f32 {
    c.pill(h).min(concentric(MENU_CARD, PAD))
}
/// What the chosen window stands on: a thumb of glass, a lit cell or a quiet
/// face, by the interface style.
fn plate(c: &Canvas, skin: Palette, slot: &Slot) {
    let Rect { x, mut y, w, mut h } = slot.hit;
    if is_row(slot) {
        (y, h) = (y + 1., h - 2.)
    }
    let (r, hue) = (round(c, h), skin.widget_accent);
    if c.theme().is_some() {
        return c.selection(x, y, w, h, r, hue, skin);
    }
    let l = Lozenge {
        x,
        y,
        w,
        h,
        r,
        ..Default::default()
    };
    c.lozenge(l, hue, skin)
}
/// The edge of the chosen picture, as it is put on the sheet. An accent too
/// near the sheet's own tone is moved toward ink until it can be seen.
fn edge(c: &Canvas, skin: Palette) -> u32 {
    if c.theme().is_some() {
        return skin.widget_accent;
    }
    if skin.focus || skin.contrast {
        return skin.ink();
    }
    let toward = if skin.light { INK } else { WHITE };
    let sheet = mix(skin.raised, toward, 0.16);
    let start = if skin.light { 0 } else { 2 };
    (start..=10)
        .map(|step| mix(skin.widget_accent, toward, step as f32 / 10.))
        .find(|ink| contrast(*ink, sheet) >= 3.2)
        .unwrap_or(toward)
}

/// A card with a picture: the window's icon and title over it.
fn card(c: &Canvas, skin: Palette, hit: Rect, picture: Rect, seen: &Seen) {
    let left = hit.x + SIDE - MAT;
    let mid = hit.y + (HEAD - MAT) / 2.;
    seen.icon(c, skin, left, mid - 9., 18.);
    let mut end = hit.x + hit.w - SIDE + MAT;
    // Without a picture the tag in its place says it.
    if seen.entry.minimized && seen.live {
        end -= 12.;
        c.glyph(Glyph::Minus, end, mid - 6., 12., LIGHT);
        end -= 6.
    }
    let x = left + 26.;
    c.fade(seen.lead(skin), || {
        c.line_of(Line {
            text: &seen.names().0,
            x,
            y: mid,
            w: end - x,
            size: 12.5,
            weight: 1,
            ink: WHITE,
            cut: Cut::End,
            right: false,
        });
    });
    // The mat ends on whole pixels, as the picture on it does.
    let mat = c.snap(MAT);
    let (x, y) = (c.snap(picture.x) - mat, c.snap(picture.y) - mat);
    let w = c.snap(picture.x + picture.w) + mat - x;
    let h = c.snap(picture.y + picture.h) + mat - y;
    let r = concentric(round(c, hit.h), SIDE - MAT);
    // A hollow in the sheet. A window of another shape stands in it with a
    // part of it to be seen on two sides.
    let shade: &[(f32, u32, f32)] = if skin.light {
        &[(0., 0, 0.12), (0.35, 0, 0.06), (1., 0, 0.045)]
    } else {
        &[(0., 0, 0.46), (0.35, 0, 0.3), (1., 0, 0.22)]
    };
    c.linear(x, y, w, h, r, false, shade);
    if !seen.live {
        absent(c, skin, picture, seen)
    }
    if !seen.chosen {
        let (half, a) = (c.px / 2., if skin.contrast { 0.45 } else { 0.12 });
        return c.ring(
            x + half,
            y + half,
            w - c.px,
            h - c.px,
            r - half,
            WHITE,
            a,
            c.px,
        );
    }
    // Two units wide, on whole pixels, half of it past the mat. It never
    // reaches the picture, which would cover it.
    let line = c.snap(2.).max(c.px);
    let out = c.snap(1.).max(c.px) - line / 2.;
    let ink = edge(c, skin);
    c.inked(false, || {
        c.ring(
            x - out,
            y - out,
            w + 2. * out,
            h + 2. * out,
            r + out,
            ink,
            if skin.focus { 0.72 } else { 1. },
            line,
        )
    })
}
/// In place of a picture: the app's icon, and why there is none.
fn absent(c: &Canvas, skin: Palette, at: Rect, seen: &Seen) {
    if skin.dither > 0. {
        // The light thins out from the foot, where the window went.
        let pitch = c.grid(4.);
        let cols = ((at.w / pitch) as usize).max(1);
        let rows = (at.h * 0.13 / pitch) as usize;
        let left = at.x + (at.w - cols as f32 * pitch) / 2.;
        let top = at.y + at.h - rows as f32 * pitch;
        c.print(left, top, (cols, rows), 4., 1., |i, j| {
            let across = (i as f32 + 0.5) / cols as f32 * 2. - 1.;
            let up = (j + 1) as f32 / rows as f32;
            Tone::new(0.5 * up * up * (1. - across * across), skin.ink())
        })
    }
    let s = (at.h * 0.36 / 4.).floor().min(12.) * 4.;
    let top = at.y + (at.h - s - 8. - TAG.0) / 2.;
    c.fade(if seen.chosen { 1. } else { 0.86 }, || {
        seen.icon(c, skin, at.x + (at.w - s) / 2., top, s)
    });
    let why = if seen.entry.minimized {
        Fallback::Minimized
    } else {
        Fallback::Unavailable
    };
    let x = at.x + (at.w - tag_width(c, why)) / 2.;
    tag(c, x, top + s + 8. + TAG.0 / 2., why)
}
fn tag_width(c: &Canvas, why: Fallback) -> f32 {
    let mark = if why == Fallback::Minimized { 15. } else { 0. };
    (c.measure(why.label(), TAG.1, 1) + mark + 16.).ceil()
}
/// A word about a window's state, with the mark of a minimized one.
fn tag(c: &Canvas, x: f32, mid: f32, why: Fallback) {
    let (w, h) = (tag_width(c, why), TAG.0);
    let (x, y) = (c.snap(x), c.snap(mid - h / 2.));
    c.fill(x, y, w, h, c.pill(h), WHITE, 0.09);
    let mut left = x + 8.;
    if why == Fallback::Minimized {
        c.glyph(Glyph::Minus, x + 7., y + (h - 11.) / 2., 11., LIGHT);
        left += 15.
    }
    // The room to its right is slack, so no letter is cut by a rounding.
    c.text(why.label(), left, y + h / 2., x + w - left, TAG.1, 1, LIGHT)
}

/// A private card: which app it is and which of the windows, and no more.
fn private_card(c: &Canvas, skin: Palette, hit: Rect, seen: &Seen) {
    let s = emblem(hit.w);
    let (mid, top) = (hit.x + hit.w / 2., hit.y + 14.);
    seen.icon(c, skin, mid - s / 2., top, s);
    let (name, number) = seen.names();
    let centred = |text: &str, y: f32, size: f32, weight: u8, ink: u32, mark: bool| {
        let lead = if mark { 15. } else { 0. };
        let mut l = Line {
            text,
            x: 0.,
            y,
            w: hit.w - 16. - lead,
            size,
            weight,
            ink,
            cut: Cut::End,
            right: false,
        };
        let left = mid - (c.renderer().width_of(&l) + lead) / 2.;
        if mark {
            c.glyph(Glyph::Minus, left, y - 5.5, 11., ink)
        }
        l.x = left + lead;
        c.line_of(l);
    };
    let (first, second) = (top + s + 17., top + s + 34.);
    let put_away = seen.entry.minimized;
    let alone = number.is_none();
    c.fade(seen.lead(skin), || {
        centred(&name, first, 12.5, 1, WHITE, put_away && alone)
    });
    if let Some(number) = number {
        centred(&number, second, 11.5, 0, skin.secondary_ink(), put_away)
    }
}

/// A row of the list. Icons, titles and apps each have a column of their own.
fn row(c: &Canvas, skin: Palette, hit: Rect, seen: &Seen) {
    let mid = hit.y + hit.h / 2.;
    let s = (hit.h * 0.14).round() * 4.;
    let size = match hit.h {
        h if h < 40. => 12.5,
        h if h < 50. => 13.5,
        _ => 14.5,
    };
    let edge = (hit.h - s) / 2.;
    seen.icon(c, skin, hit.x + edge, mid - s / 2., s);
    let left = hit.x + edge + s + 12.;
    let mut end = hit.x + hit.w - 14.;
    let (name, other) = seen.names();
    if let Some(other) = other {
        let w = (hit.w * 0.26).round();
        end -= w;
        c.line_of(Line {
            text: &other,
            x: end,
            y: mid,
            w,
            size: 12.,
            weight: 0,
            ink: skin.secondary_ink(),
            cut: Cut::End,
            right: false,
        });
        end -= 14.
    }
    if seen.entry.minimized {
        end -= tag_width(c, Fallback::Minimized);
        tag(c, end, mid, Fallback::Minimized);
        end -= 12.
    }
    c.fade(seen.lead(skin), || {
        c.line_of(Line {
            text: &name,
            x: left,
            y: mid,
            w: end - left,
            size,
            weight: 1,
            ink: WHITE,
            cut: Cut::End,
            right: false,
        });
    })
}

/// The width of the field in a foot with this much room before the count, and
/// whether a track still fits between the arrows of a grid with more pages.
/// Neither depends on what is typed, so nothing moves under the letters.
fn field_room(space: f32, arrows: bool) -> (f32, bool) {
    let room = space - APART - if arrows { ARROWS } else { 0. };
    let less = room - TRACK - TRACK_GAP;
    let track = arrows && less >= FIELD.1;
    let w = if track { less } else { room };
    (w.min(FIELD.0), track)
}
/// What is typed to find a window, with the caret behind it. Its end is what
/// is being written, so a long one is pushed out of view at its begin.
fn field(c: &Canvas, skin: Palette, at: Rect, typed: &str, ask: &[&str]) {
    let (x, y) = (c.snap(at.x), c.snap(at.y));
    let (w, h) = (c.snap(at.x + at.w) - x, c.snap(at.h));
    let r = round(c, h);
    c.fill(x, y, w, h, r, WHITE, 0.08);
    // A contrast theme has put its own line around that face.
    if c.theme().is_none() {
        let (half, a) = (c.px / 2., if skin.contrast { 0.45 } else { 0.16 });
        c.ring(
            x + half,
            y + half,
            w - c.px,
            h - c.px,
            r - half,
            WHITE,
            a,
            c.px,
        )
    }
    let mid = y + h / 2.;
    c.glyph(Glyph::Search, x + 8., mid - 6., 12., LIGHT);
    let (from, room) = (x + TYPED, w - TYPED - 8.);
    let line = |text, x, weight, ink| Line {
        text,
        x,
        y: mid,
        w: 8192.,
        size: 12.5,
        weight,
        ink,
        cut: Cut::End,
        right: false,
    };
    let mut caret = from;
    if typed.is_empty() {
        let fits = |t: &&str| c.measure(t, 12.5, 0) + 5. <= room;
        if let Some(ask) = ask.iter().copied().find(fits) {
            c.line_of(line(ask, from + 4., 0, skin.secondary_ink()));
        }
    } else {
        let wide = c.renderer().line_width(typed, 12.5, 1);
        let start = from - (wide + 2. - room).max(0.);
        c.clip(from - 1., y, room + 2., h, || {
            c.line_of(line(typed, start, 1, WHITE));
        });
        caret = start + wide + 1.
    }
    let tall = c.snap(14.);
    c.fill(
        c.snap(caret),
        c.snap(mid - 7.),
        c.px.max(1.),
        tall,
        0.,
        WHITE,
        0.95,
    )
}

/// The foot of the panel: the keys at its left, and at its right which window
/// is chosen. Where there are more pages it also says which one this is. While
/// a window is being found the field takes the place of the keys, and once
/// something is typed the matches are counted instead.
fn foot(
    c: &Canvas,
    skin: Palette,
    layout: &Layout,
    entries: &[Entry],
    selected: usize,
    first: usize,
    find: Option<(&str, usize)>,
) {
    let (count, page) = (entries.len(), layout.slots.len());
    let body = panel(layout);
    let top = body.y + body.h - FOOT;
    c.local(body.x, 0., 1., || c.menu_line(top, body.w));
    let mid = top + FOOT / 2.;
    let (left, right) = (body.x + INSET, body.x + body.w - INSET);
    let weight = 1 | TABULAR;
    // Room for the widest number, so nothing moves while the choice does.
    let mut wide = c.measure(&format!("{count} of {count}"), 12., weight);
    if find.is_some() {
        wide = wide
            .max(c.measure(&format!("{count} matches"), 12., weight))
            .max(c.measure(NO_MATCHES, 12., weight))
    }
    let wide = wide.ceil() + 2.;
    let mut end = right - wide;
    let found = find.filter(|(typed, _)| !typed.is_empty()).map(|(_, n)| n);
    let say = |at: &str, ink: u32| c.text_right(at, end, mid, wide, 12., weight, ink);
    match found {
        None => say(
            &format!("{} of {count}", selected.min(count - 1) + 1),
            LIGHT,
        ),
        Some(0) => say(NO_MATCHES, WHITE),
        Some(1) => say("1 match", LIGHT),
        Some(n) => say(&format!("{n} matches"), LIGHT),
    }
    let arrows = count > page && !is_row(&layout.slots[0]);
    let (field_w, long_pager) = match find {
        Some(_) => field_room(end - left, arrows),
        None => (0., true),
    };
    if count > page {
        let r = if skin.dither > 0. { 0. } else { 1.5 };
        let track = |x: f32, y: f32, w: f32, h: f32, a: f32| {
            c.fill(c.snap(x), c.snap(y), c.snap(w), c.snap(h), r, WHITE, a)
        };
        let faint = if skin.contrast { 0.4 } else { 0.16 };
        if !arrows {
            // A list turns its pages downward. Its track stands beside it,
            // clear of the panel's corner.
            let last = layout.slots[page - 1].hit;
            let from = layout.slots[0].hit.y + 6.;
            let long = last.y + last.h - 6. - from;
            let (at, part) = thumb(first, page, count, long);
            let x = body.x + body.w - 6.;
            track(x, from, 3., long, faint);
            track(x, from + at, 3., part, 0.85)
        } else {
            let arrow = |glyph: Glyph, x: f32, more: bool| {
                c.fade(if more { 1. } else { 0.32 }, || {
                    c.glyph(glyph, x, mid - 6., 12., LIGHT)
                })
            };
            end -= 12. + 12.;
            arrow(Glyph::Right, end, first + page < count);
            if long_pager {
                end -= TRACK_GAP + TRACK;
                let (at, part) = thumb(first, page, count, TRACK);
                track(end, mid - 1.5, TRACK, 3., faint);
                track(end + at, mid - 1.5, part, 3., 0.85)
            }
            end -= 4. + 12.;
            arrow(Glyph::Left, end, first > 0)
        }
    }
    let (mut from, mut keys) = (left, KEYS);
    if let Some((typed, _)) = find {
        let at = Rect {
            x: left,
            y: mid - FIELD_H / 2.,
            w: field_w,
            h: FIELD_H,
        };
        let titled = entries.iter().any(|e| !e.title.is_empty());
        field(c, skin, at, typed, if titled { ASK } else { ASK_APP });
        from += field_w + APART;
        keys = match found {
            Some(0) => NO_MATCH,
            None | Some(1) => ONE,
            Some(_) => SEVERAL,
        }
    }
    let space = end - 20. - from;
    let keys = keys.iter().find(|k| c.measure(k, 11.5, 0) + 1. <= space);
    if let Some(keys) = keys {
        c.text(keys, from, mid, space, 11.5, 0, skin.secondary_ink())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        cards_review::{ground, looks},
        window_preview::thick,
    };
    use render::*;
    use std::sync::Arc;

    /// Work areas from a small display at a large scale to a wide one, and
    /// one that stands upright.
    const ROOMS: [(f32, f32); 8] = [
        (320., 200.),
        (640., 312.),
        (1024., 728.),
        (1366., 728.),
        (1920., 1032.),
        (2560., 1392.),
        (3440., 1392.),
        (1080., 1872.),
    ];
    fn prefs(layout: SwitcherLayout, size: PreviewSize, private: bool) -> Preferences {
        Preferences {
            switcher_layout: layout,
            switcher_size: size,
            switcher_private: private,
            ..Default::default()
        }
    }
    fn every(mut check: impl FnMut(&Preferences, (f32, f32), usize, Layout)) {
        for &kind in SwitcherLayout::ALL {
            for &size in PreviewSize::ALL {
                for private in [false, true] {
                    let p = prefs(kind, size, private);
                    for room in ROOMS {
                        for count in 0..=40 {
                            check(&p, room, count, layout(count, room, &p))
                        }
                    }
                }
            }
        }
    }
    fn inside(a: Rect, b: Rect) -> bool {
        a.x >= b.x && a.y >= b.y && a.x + a.w <= b.x + b.w && a.y + a.h <= b.y + b.h
    }
    #[test]
    fn everything_stays_on_the_panel_and_the_panel_on_the_display() {
        every(|p, room, count, l| {
            let at = format!(
                "{:?} {:?} {count} in {room:?}",
                p.switcher_layout, p.switcher_size
            );
            assert!(l.w <= room.0 && l.h <= room.1, "{at}: {} {}", l.w, l.h);
            assert_eq!(l.slots.is_empty(), count == 0, "{at}");
            assert!(l.slots.len() <= count.min(MOST), "{at}");
            assert!(
                l.columns >= 1 && l.columns <= l.slots.len().max(1),
                "{at}: {}",
                l.columns
            );
            let mut body = panel(&l);
            body.h -= FOOT;
            for (i, slot) in l.slots.iter().enumerate() {
                assert!(slot.hit.w > 0. && slot.hit.h > 0. && inside(slot.hit, body));
                if let Some(picture) = slot.picture {
                    assert!(picture.w >= 120. && inside(picture, slot.hit), "{at}")
                }
                for other in &l.slots[..i] {
                    let (a, b) = (slot.hit, other.hit);
                    assert!(
                        a.x >= b.x + b.w || b.x >= a.x + a.w || a.y >= b.y + b.h,
                        "{at}: {i}"
                    )
                }
            }
        })
    }
    /// The arrow keys go by `columns`, so it has to be what is seen.
    #[test]
    fn columns_are_what_the_eye_counts() {
        every(|p, _, _, l| {
            if let Some(first) = l.slots.first() {
                let row = l.slots.iter().filter(|s| s.hit.y == first.hit.y).count();
                assert_eq!(row, l.columns);
                match p.switcher_layout {
                    SwitcherLayout::List => assert_eq!(l.columns, 1),
                    SwitcherLayout::Strip if !is_row(first) => {
                        assert_eq!(l.columns, l.slots.len())
                    }
                    _ => {}
                }
            }
        })
    }
    #[test]
    fn neither_a_list_nor_a_private_panel_has_a_place_for_a_picture() {
        every(|p, _, _, l| {
            let bare = p.switcher_private || p.switcher_layout == SwitcherLayout::List;
            let none = l.slots.iter().all(|s| s.picture.is_none());
            assert!(!bare || none)
        });
        // Private previews on the Dock count here as well.
        let p = Preferences {
            preview_private: true,
            ..Default::default()
        };
        let l = layout(5, ROOMS[4], &p);
        assert!(l
            .slots
            .iter()
            .all(|s| s.picture.is_none() && s.hit.h > TALLEST_ROW))
    }
    #[test]
    fn a_long_list_turns_pages_and_a_short_one_is_shown_whole() {
        for &size in PreviewSize::ALL {
            let grid = prefs(SwitcherLayout::Grid, size, false);
            for count in 1..=MOST {
                assert_eq!(layout(count, ROOMS[4], &grid).slots.len(), count)
            }
            assert_eq!(layout(90, ROOMS[4], &grid).slots.len(), MOST);
            let strip = prefs(SwitcherLayout::Strip, size, false);
            let l = layout(90, ROOMS[3], &strip);
            assert!((2..MOST).contains(&l.slots.len()));
            let list = prefs(SwitcherLayout::List, size, false);
            assert_eq!(layout(90, ROOMS[4], &list).slots.len(), MOST)
        }
    }
    #[test]
    fn each_size_is_larger_than_the_one_before() {
        use PreviewSize::*;
        for &kind in SwitcherLayout::ALL {
            for private in [false, true] {
                let area = |size| {
                    let hit = layout(3, ROOMS[4], &prefs(kind, size, private)).slots[0].hit;
                    hit.w * hit.h
                };
                assert!(area(Compact) < area(Standard) && area(Standard) < area(Large))
            }
        }
    }
    /// The compositor draws square corners. They lie inside the round ones of
    /// the mat in every corner style.
    #[test]
    fn a_square_picture_fits_on_its_round_mat() {
        for &style in CornerStyle::ALL {
            let plate = style.radius(192.).min(concentric(MENU_CARD, PAD));
            let r = concentric(plate, SIDE - MAT);
            let far = (r - MAT).max(0.) * std::f32::consts::SQRT_2;
            assert!(far <= r, "{style:?}: {r}")
        }
    }
    #[test]
    fn the_track_goes_from_one_end_to_the_other() {
        assert_eq!(thumb(0, 12, 30, 40.), (0., 16.));
        let (at, long) = thumb(24, 12, 30, 40.);
        assert_eq!(at + long, 40.);
        let (at, long) = thumb(996, 12, 1000, 40.);
        assert!(long == 8. && at + long == 40.)
    }

    fn sample(n: usize, private: bool) -> Vec<Entry> {
        const WINDOWS: [(&str, &str, u32); 9] = [
            ("face.rs - sable - Editor", "Editor", 0x3d8bfd),
            (
                "📐 Drawing on a layered window, with every sample",
                "Browser",
                0xf0883e,
            ),
            ("Quarterly plan", "Documents", 0x2f9e6e),
            ("Terminal", "Terminal", 0x8a8a94),
            ("تقرير المبيعات للربع الأخير", "Tables", 0x34a853),
            ("", "Player", 0xd94f8a),
            ("Inbox (12)", "Mail", 0x5b6cf0),
            ("Holiday, 214 pictures", "Photos", 0xc9a227),
            ("Untitled", "Window", 0),
        ];
        let of = |i: usize| {
            let (title, app, hue) = WINDOWS[i % WINDOWS.len()];
            let ink = [hue as u8, (hue >> 8) as u8, (hue >> 16) as u8, 255];
            let icon = Image {
                width: 48,
                height: 48,
                pixels: (0..48 * 48)
                    .flat_map(|p: i32| {
                        let (x, y) = (p % 48 - 24, p / 48 - 24);
                        if x * x + y * y < 480 {
                            ink
                        } else {
                            [0; 4]
                        }
                    })
                    .collect(),
            };
            Entry {
                raw: i + 1,
                pid: 1,
                title: if private { "" } else { title }.into(),
                app: app.into(),
                icon: (hue != 0).then(|| Arc::new(icon)),
                minimized: i % 4 == 2,
            }
        };
        (0..n).map(of).collect()
    }
    #[test]
    fn a_window_without_a_title_goes_by_its_app_and_number() {
        let name = |title: &str, app: &str| {
            let entry = Entry {
                raw: 1,
                pid: 1,
                title: title.into(),
                app: app.into(),
                icon: None,
                minimized: false,
            };
            let seen = Seen {
                entry: &entry,
                n: 3,
                chosen: false,
                live: false,
            };
            let (a, b) = seen.names();
            (a.into_owned(), b.map(Cow::into_owned))
        };
        let of = |a: &str, b: Option<&str>| (a.to_string(), b.map(str::to_string));
        assert_eq!(name("Plan", "Documents"), of("Plan", Some("Documents")));
        assert_eq!(name("Terminal", "Terminal"), of("Terminal", None));
        assert_eq!(name("", "Browser"), of("Browser", Some("Window 3")));
        for unknown in ["", "Window", "Window 3"] {
            assert_eq!(name("", unknown), of("Window 3", None))
        }
    }
    fn paint(r: &Renderer, skin: Palette, l: &Layout, all: &[Entry], at: usize) -> Image {
        finding(r, skin, l, all, at, None)
    }
    fn finding(
        r: &Renderer,
        skin: Palette,
        l: &Layout,
        all: &[Entry],
        at: usize,
        find: Option<(&str, usize)>,
    ) -> Image {
        let first = at / l.slots.len().max(1) * l.slots.len();
        r.snapshot(l.w, l.h, 1., |c| {
            draw(c, skin, l, all, at, first, &[true], find)
        })
        .unwrap()
    }
    fn foot_of(l: &Layout) -> Rect {
        let mut at = panel(l);
        at.y += at.h - FOOT;
        at.h = FOOT;
        at
    }
    /// One column of many pages, on a narrow display that stands upright.
    fn narrow() -> Layout {
        let p = prefs(SwitcherLayout::Grid, PreviewSize::Compact, false);
        layout(30, (320., 900.), &p)
    }
    /// Where two pictures of one panel differ, in a box of it.
    fn differs(a: &Image, b: &Image, at: Rect) -> bool {
        (at.y as usize..(at.y + at.h) as usize).any(|y| {
            let row = (y * a.width as usize + at.x as usize) * 4;
            let row = row..row + at.w as usize * 4;
            a.pixels[row.clone()] != b.pixels[row]
        })
    }
    #[test]
    fn the_choice_can_be_seen_in_every_style() {
        let (r, _) = headless(16, 16).unwrap();
        for (name, style, material) in looks() {
            for &kind in SwitcherLayout::ALL {
                for private in [false, true] {
                    let p = Preferences {
                        interface_style: style,
                        ..prefs(kind, PreviewSize::Compact, private)
                    };
                    let skin = dressed(&p, material);
                    let all = sample(7, private);
                    let l = layout(7, ROOMS[4], &p);
                    let (a, b) = (paint(&r, skin, &l, &all, 0), paint(&r, skin, &l, &all, 1));
                    for (i, slot) in l.slots.iter().take(2).enumerate() {
                        assert!(differs(&a, &b, slot.hit), "{name} {kind:?} {i}")
                    }
                    // Glass casts a shadow. A depth of 5 reaches at most
                    // ceil(5 * (0.4 * 2.6 + 0.3)) + 2 = 9 px at 1x (render::shadow).
                    // Check every other pixel of every unselected card.
                    for slot in &l.slots[2..] {
                        let mut fixed = slot.hit;
                        if style == InterfaceStyle::Sable {
                            for choice in &l.slots[..2] {
                                let r = choice.hit;
                                let dx = r.x + r.w + 9. - fixed.x;
                                let dy = r.y + r.h + 9. - fixed.y;
                                if dx <= 0. || dy <= 0. || fixed.x + fixed.w <= r.x - 9. {
                                    continue;
                                }
                                if fixed.y >= r.y + r.h {
                                    fixed.y += dy;
                                    fixed.h -= dy;
                                } else {
                                    fixed.x += dx;
                                    fixed.w -= dx;
                                }
                            }
                        }
                        assert!(fixed.w > 0. && fixed.h > 0.);
                        assert!(!differs(&a, &b, fixed), "{name} {kind:?} {fixed:?}");
                    }
                }
            }
        }
    }
    /// A window may close and a picture may fail at any moment.
    #[test]
    fn odd_numbers_are_drawn_without_harm() {
        let (r, _) = headless(16, 16).unwrap();
        let p = prefs(SwitcherLayout::Grid, PreviewSize::Standard, false);
        let skin = dressed(&p, Material::PureObsidian);
        let l = layout(30, ROOMS[3], &p);
        for (count, selected, first) in [(0, 0, 0), (1, 9, 0), (30, 29, 24), (5, 2, 24)] {
            let all = sample(count, false);
            for find in [None, Some(("", 0)), Some(("a", 0)), Some(("a", 99))] {
                r.snapshot(l.w, l.h, 1.25, |c| {
                    draw(c, skin, &l, &all, selected, first, &[], find)
                })
                .unwrap();
            }
        }
        let l = layout(0, ROOMS[0], &p);
        assert!(paint(&r, skin, &l, &[], 0).pixels.iter().any(|v| *v > 0))
    }
    #[test]
    fn the_field_has_room_beside_the_count_and_the_pages() {
        // As wide as "100 matches", and some more.
        const COUNT: f32 = 76.;
        let check = |count: usize, l: &Layout| {
            let arrows = count > l.slots.len() && !is_row(&l.slots[0]);
            let space = panel(l).w - 2. * INSET - COUNT;
            let (w, track) = field_room(space, arrows);
            let pages = match (arrows, track) {
                (false, _) => 0.,
                (_, false) => ARROWS,
                _ => ARROWS + TRACK_GAP + TRACK,
            };
            assert!(w >= 70. && w <= FIELD.0, "{count}: {w}");
            assert!(w + APART + pages <= space, "{count}: {w} in {space}");
            (arrows, track)
        };
        every(|_, _, count, l| {
            if count > 0 {
                check(count, &l);
            }
        });
        // Here the track gives way. The arrows still tell of more pages.
        assert_eq!(check(30, &narrow()), (true, false))
    }
    #[test]
    fn shorter_words_stand_in_where_there_is_less_room() {
        let (r, _) = headless(16, 16).unwrap();
        for words in [KEYS, ASK, ASK_APP, SEVERAL] {
            let wide = |t: &str| r.measure(t, 12., 0);
            assert!(words.windows(2).all(|w| wide(w[0]) > wide(w[1])))
        }
        assert!(KEYS[0].contains("Space"))
    }
    #[test]
    fn what_is_typed_can_be_seen_in_every_style() {
        let (r, _) = headless(16, 16).unwrap();
        let long = "w".repeat(80);
        for (name, style, material) in looks() {
            let p = Preferences {
                interface_style: style,
                ..prefs(SwitcherLayout::Grid, PreviewSize::Compact, false)
            };
            let skin = dressed(&p, material);
            let all = sample(7, false);
            let l = layout(7, ROOMS[4], &p);
            let of = |find: Option<(&str, usize)>| finding(&r, skin, &l, &all, 1, find);
            let keys = of(None);
            let empty = of(Some(("", 7)));
            let some = of(Some(("w", 2)));
            let none = of(Some(("w", 0)));
            let foot = foot_of(&l);
            assert!(differs(&keys, &empty, foot), "{name}: empty");
            assert!(differs(&empty, &some, foot), "{name}: typed");
            assert!(differs(&some, &none, foot), "{name}: no match");
            // Only without a match does no window look chosen.
            let chosen = l.slots[1].hit;
            assert!(!differs(&keys, &empty, chosen), "{name}");
            assert!(!differs(&empty, &some, chosen), "{name}");
            assert!(differs(&some, &none, chosen), "{name}");
            // A long one stays in its field, and nothing beside it moves.
            let mut beside = foot;
            beside.x += INSET + FIELD.0;
            beside.w -= INSET + FIELD.0;
            let much = of(Some((&long, 2)));
            assert!(differs(&some, &much, foot), "{name}: long");
            assert!(!differs(&some, &much, beside), "{name}: beside");
        }
    }
    #[test]
    fn a_long_word_never_reaches_the_pages_of_a_narrow_panel() {
        let (r, _) = headless(16, 16).unwrap();
        let p = prefs(SwitcherLayout::Grid, PreviewSize::Compact, false);
        let (skin, l) = (dressed(&p, Material::PureObsidian), narrow());
        let all = sample(30, false);
        let of = |typed: &str| finding(&r, skin, &l, &all, 7, Some((typed, 12)));
        let mut beside = foot_of(&l);
        // The arrows, and the least the count takes.
        let w = INSET + 60. + ARROWS;
        beside.x += beside.w - w;
        beside.w = w;
        assert!(!differs(&of("w"), &of(&"w".repeat(80)), beside))
    }
    /// A private window has no title, so the field does not ask for one.
    #[test]
    fn a_private_field_asks_for_an_app_alone() {
        let (r, _) = headless(16, 16).unwrap();
        let p = prefs(SwitcherLayout::List, PreviewSize::Compact, true);
        let skin = dressed(&p, Material::PureObsidian);
        let l = layout(7, ROOMS[4], &p);
        let (open, private) = (sample(7, false), sample(7, true));
        let same = |find| {
            let of = |all: &[Entry]| finding(&r, skin, &l, all, 1, find);
            !differs(&of(&open), &of(&private), foot_of(&l))
        };
        assert!(same(None) && same(Some(("w", 2))) && !same(Some(("", 7))))
    }
    fn dressed(p: &Preferences, material: Material) -> Palette {
        let look = Look {
            material,
            ..Default::default()
        };
        thick(Palette::for_preferences(look, true, p, p.accent.ramp().live).lifted())
    }
    /// What the compositor does: a square picture in the window's own shape.
    fn stand_in(c: &Canvas, i: usize, at: Rect) {
        const SHAPES: [(i32, i32); 4] = [(1600, 1000), (1920, 1040), (820, 1180), (1280, 960)];
        let (w, h) = SHAPES[i % SHAPES.len()];
        let Rect { x, y, w, h } = crate::window_preview::letterbox(w, h, at);
        let (page, ink) = if i % 3 == 1 {
            (0xf4f4f1, 0x3a3a40)
        } else {
            (0x1d2129, 0xaab4c8)
        };
        c.fill(x, y, w, h, 0., page, 1.);
        c.fill(x, y, w, h * 0.07, 0., ink, 0.22);
        for line in 0..9 {
            let wide = w * (0.35 + 0.06 * ((line * 5 + i) % 8) as f32);
            let y = y + h * (0.15 + 0.085 * line as f32);
            c.fill(x + w * 0.08, y, wide, h * 0.03, 0., ink, 0.6)
        }
    }
    /// Pictures of the switcher for the eye, one for each look:
    /// `SABLE_SWITCHER_OUT=<dir> cargo test --locked -p sable --bin sable switcher::face -- --ignored`
    #[test]
    #[ignore]
    fn switcher_in_every_style() {
        let Some(dir) = std::env::var_os("SABLE_SWITCHER_OUT") else {
            return;
        };
        use PreviewSize::*;
        use SwitcherLayout::*;
        let (r, _) = headless(16, 16).unwrap();
        let theme = ContrastTheme {
            window: 0x000000,
            text: 0xffffff,
            highlight: 0xd6b4fd,
            chosen: 0x2b2b2b,
        };
        let all = looks().into_iter().map(|look| (look, None));
        let contrast = ("contrast", InterfaceStyle::Sable, Material::PureObsidian);
        for ((name, style, material), theme) in all.chain([(contrast, Some(theme))]) {
            // How it is set, how many windows there are, which is chosen and
            // what is being found.
            let cases = [
                (prefs(Grid, Standard, false), 7, 1, None),
                (prefs(Grid, Compact, false), 30, 17, None),
                (prefs(Strip, Large, false), 9, 1, None),
                (prefs(List, Standard, false), 17, 1, None),
                (prefs(Grid, Standard, true), 8, 2, None),
                (prefs(Grid, Standard, false), 1, 0, None),
                (prefs(Grid, Standard, false), 0, 0, None),
                (prefs(Grid, Compact, false), 4, 1, Some(("", 4))),
                (prefs(Grid, Compact, false), 30, 17, Some(("editor", 4))),
                (prefs(List, Compact, false), 4, 1, Some(("zebra", 0))),
                (prefs(Grid, Compact, true), 3, 1, Some(("", 3))),
                (prefs(Grid, Standard, false), 1, 0, Some(("editor", 1))),
            ];
            let cases = cases.map(|(p, count, at, find)| {
                let p = Preferences {
                    interface_style: style,
                    focus_desktop: true,
                    ..p
                };
                let l = layout(count, ROOMS[3], &p);
                let private = p.switcher_private;
                (dressed(&p, material), l, sample(count, private), at, find)
            });
            let w = cases.iter().map(|(_, l, ..)| l.w).fold(0., f32::max);
            let h = cases.iter().map(|(_, l, ..)| l.h).sum::<f32>();
            r.set_theme(theme);
            let image = r.snapshot(w, h, 1.5, |c| {
                ground(c, cases[0].0, (w, h));
                let mut y = 0.;
                for (skin, l, all, at, find) in &cases {
                    let skin = theme.map_or(*skin, |t| skin.themed(t));
                    let page = l.slots.len();
                    let first = at / page.max(1) * page;
                    let live: Vec<bool> = all[first..]
                        .iter()
                        .take(page)
                        .enumerate()
                        .map(|(i, e)| !e.minimized && i != 3)
                        .collect();
                    c.local((w - l.w) / 2., y, 1., || {
                        draw(c, skin, l, all, *at, first, &live, *find);
                        let _own = c.own_colours();
                        for (i, slot) in l.slots.iter().enumerate() {
                            if let Some(at) = slot.picture.filter(|_| live.get(i) == Some(&true)) {
                                stand_in(c, i, at)
                            }
                        }
                    });
                    y += l.h
                }
            });
            r.set_theme(None);
            let png = encode_png(&image.unwrap()).unwrap();
            std::fs::write(std::path::Path::new(&dir).join(format!("{name}.png")), png).unwrap()
        }
    }
}
