//! The Shelf as Search shows it before anything is typed: a card for each
//! thing on it, with its picture or its first lines, what it is and when it
//! was made. A card can be opened, given its menu, or dragged out as a file.
use super::*;
use artifacts::Kind as Made;

/// The card's inset round its picture, and the caption under it.
const INSET: f32 = 5.;
const CAPTION: f32 = 41.;
const GAP: f32 = 10.;
const EDGE: f32 = 16.;
/// A picture's height against its width. `shelf::CARD` is cut to it.
const SHAPE: f32 = 0.5;
/// How far the pointer moves with a card held before the card lifts.
const LIFT: f32 = 6.;

impl Launcher {
    /// Whether the Shelf shows as cards: it is the chosen type and nothing
    /// has been typed. A search of the Shelf is a list like any other.
    pub fn cards(&self) -> bool {
        self.category == SearchCategory::Shelf
            && self.query.is_empty()
            && self.argument.is_none()
            && self.pinning.is_none()
            && !self.search.hits.is_empty()
    }
    pub fn columns(&self) -> usize {
        (((self.left() - 2. * EDGE + GAP) / 176.) as usize).clamp(2, 4)
    }
    fn card_width(&self) -> f32 {
        let n = self.columns() as f32;
        (self.left() - 2. * EDGE - (n - 1.) * GAP) / n
    }
    pub(super) fn card_height(&self) -> f32 {
        (self.card_width() - 2. * INSET) * SHAPE + INSET + CAPTION
    }
    pub(super) fn card_left(&self, i: usize) -> f32 {
        EDGE + (i % self.columns()) as f32 * (self.card_width() + GAP)
    }
    pub(super) fn card_top(&self, i: usize) -> f32 {
        92. + (i / self.columns()) as f32 * (self.card_height() + GAP)
    }
    pub(super) fn card_at(&self, x: f32, y: f32) -> Option<usize> {
        self.visible_rows()
            .find(|&(i, top, _)| {
                let left = self.card_left(i);
                (left..left + self.card_width()).contains(&x)
                    && (top..top + self.card_height()).contains(&y)
            })
            .map(|r| r.0)
    }
    /// Move the selection by `by` cards, and stay on the Shelf at its ends.
    pub fn step(&mut self, by: isize) {
        let last = self.search.hits.len() as isize - 1;
        let to = self.search.index() as isize + by;
        if (0..=last).contains(&to) {
            self.select(to as usize)
        } else if by > 1 {
            // Down from the row above a short last row lands on its end.
            self.select(last as usize)
        }
    }
    /// The card that lifts off now that the pointer is at `x`, `y`.
    pub fn lifted(&self, x: f32, y: f32) -> Option<usize> {
        let Some(Hit::Row(i)) = self.pressed.filter(|_| self.cards()) else {
            return None;
        };
        let (dx, dy) = (x - self.press_at.0, y - self.press_at.1);
        (dx.hypot(dy) > LIFT).then_some(i)
    }
    /// The things on show whose pictures the cards want.
    pub fn card_wants(&self) -> Vec<u64> {
        if !self.cards() {
            return vec![];
        }
        self.visible_rows()
            .filter_map(|(i, ..)| self.artifact(self.search.entry(self.search.hits[i].id)?))
            .filter(|a| matches!(a.kind, Made::Shot | Made::Clip))
            .map(|a| a.id)
            .collect()
    }
    pub(super) fn draw_cards(&self, c: &Canvas, p: Palette) {
        let (w, h) = (self.card_width(), self.card_height());
        let secondary = p.secondary_ink();
        c.text(
            "On your Shelf",
            EDGE + 10.,
            80. - self.scroll.x,
            200.,
            12.,
            1,
            secondary,
        );
        for (i, y, _) in self.visible_rows() {
            let Some(a) = self
                .search
                .entry(self.search.hits[i].id)
                .and_then(|e| self.artifact(e))
            else {
                continue;
            };
            let hot = self.hover.amount(Hit::Row(i));
            let held = self.pressed == Some(Hit::Row(i));
            // A card rises to the pointer and sits back while it is held.
            let rise = if held { 0. } else { 2. * hot };
            c.fade(self.edge(y).max(0.12), || {
                c.local(self.card_left(i), y - rise, 1., || {
                    self.card(c, a, (w, h), hot, p)
                })
            })
        }
        // One ring for the selection, which glides from card to card.
        let (x, y) = (self.selected_x.x, self.selected_y.x - self.scroll.x);
        let ink = if p.contrast { WHITE } else { self.hue };
        c.fade(self.edge(y).max(0.12), || {
            c.ring(x - 2., y - 2., w + 4., h + 4., 14., ink, 0.24, 2.);
            c.ring(x, y, w, h, 12., ink, 1., 1.5)
        })
    }
    fn card(&self, c: &Canvas, a: &artifacts::Artifact, (w, h): (f32, f32), hot: f32, p: Palette) {
        let secondary = p.secondary_ink();
        c.fill(0., 0., w, h, 12., WHITE, 0.05 + 0.035 * hot);
        c.ring(
            0.,
            0.,
            w,
            h,
            12.,
            WHITE,
            if p.contrast { 0.45 } else { 0.09 },
            c.px,
        );
        let (pw, ph) = (w - 2. * INSET, (w - 2. * INSET) * SHAPE);
        c.local(INSET, INSET, 1., || self.card_face(c, a, pw, ph));
        let base = INSET + ph;
        let grip = 14. * hot;
        c.text(&a.title, 11., base + 14., w - 22. - grip, 12.5, 1, WHITE);
        c.text(
            &crate::shelf::age(a.at),
            11.,
            base + 30.,
            w - 60.,
            11.5,
            0,
            secondary,
        );
        // Six points at the corner say the card can be carried off.
        if hot > 0. {
            for i in 0..6 {
                let (x, y) = ((i % 2) as f32 * 4.5, (i / 2) as f32 * 4.5);
                c.dot(w - 17. + x, base + 17. + y, 1.2, secondary, hot)
            }
        }
    }
    /// A card's picture, or the first lines of its text, under its mark.
    fn card_face(&self, c: &Canvas, a: &artifacts::Artifact, w: f32, h: f32) {
        let picture = self.shelf.cards.get(&a.id);
        if let Some(img) = picture {
            c.inked(false, || {
                c.rounded_image_arc(img, 0., 0., w, h, 8., false);
                c.ring(0., 0., w, h, 8., WHITE, 0.14, c.px)
            })
        } else {
            c.well(0., 0., w, h, 8.);
            if a.text.trim().is_empty() {
                c.glyph(
                    crate::shelf::glyph(a.kind),
                    w / 2. - 14.,
                    h / 2. - 14.,
                    28.,
                    DIM,
                )
            } else {
                c.clip(0., 0., w, h - 26., || {
                    c.excerpt(&a.text, 11., 14., w - 22., 11.5, 4, LIGHT)
                })
            }
        }
        // The mark owns its ink, so it reads on a white page and a black
        // terminal alike.
        c.inked(false, || {
            let tag = crate::shelf::tag(a.kind);
            let mark = 27. + c.measure(tag, 10.5, 1);
            c.fill(6., h - 25., mark, 19., 6., 0x0c0c10, 0.82);
            c.ring(6., h - 25., mark, 19., 6., WHITE, 0.16, c.px);
            c.glyph(crate::shelf::glyph(a.kind), 10., h - 21.5, 12., WHITE);
            c.text(tag, 25., h - 16., mark, 10.5, 1, WHITE);
            if a.kind == Made::Clip && a.dur_ms > 0 {
                let time = Timecode::new(a.dur_ms.div_ceil(1000).max(1));
                c.clip_mark(w - 6., h - 21., &time, 1., 1.)
            }
        })
    }
    /// An empty Shelf: three blank cards fanned out, waiting for the first.
    pub(super) fn empty_shelf(&self, c: &Canvas, p: Palette) {
        let mid = self.width() / 2.;
        c.glow(mid, 178., 150., 70., self.hue, 0.13);
        for (turn, dx, glyph) in [
            (-11., -66., Glyph::Wave),
            (11., 66., Glyph::Reply),
            (0., 0., Glyph::Image),
        ] {
            c.rotated(turn, mid + dx, 250., || {
                let (x, y) = (mid + dx - 48., 138. - if dx == 0. { 10. } else { 0. });
                let skin = p.lifted();
                c.inked(skin.light, || {
                    c.shadow(x, y, 96., 74., 11., 9.);
                    let face = if skin.light { 0xf6f6fa } else { 0x212128 };
                    c.inked(false, || c.fill(x, y, 96., 74., 11., face, 1.));
                    c.ring(x, y, 96., 74., 11., WHITE, 0.2, c.px);
                    let ink = if dx == 0. { WHITE } else { p.secondary_ink() };
                    c.glyph(glyph, x + 34., y + 17., 28., ink);
                    c.fill(x + 12., y + 57., 44., 4., 2., WHITE, 0.2);
                    c.fill(x + 60., y + 57., 20., 4., 2., WHITE, 0.1)
                })
            })
        }
        let width = self.width() - 40.;
        c.text_center("Your Shelf is ready", 20., 256., width, 18., 1, WHITE);
        c.text_center(
            "Captures, voice notes and answers gather here.",
            20.,
            283.,
            width,
            13.,
            0,
            p.secondary_ink(),
        );
        c.text_center(
            "Drop a file on the Notch to keep it at hand.",
            20.,
            303.,
            width,
            13.,
            0,
            p.secondary_ink(),
        )
    }
}

#[cfg(test)]
pub(super) fn stocked(root: &std::path::Path) -> Launcher {
    let mut b = Launcher::new(true);
    let _ = std::fs::remove_dir_all(root);
    let store = artifacts::Store::open(root, |path, bytes| std::fs::write(path, bytes)).unwrap();
    let writer = store.writer();
    let now = artifacts::now_ms();
    for (i, (kind, title, text)) in [
        (Made::Shot, "Coast poster, second proof", ""),
        (Made::Note, "What changed in the brief", "The client wants the horizon lower and the type set in one weight. Keep the warm light, lose the gull."),
        (Made::Clip, "Scroll study", ""),
        (Made::Transcript, "Walk home, Tuesday", "Start with the quiet version. If the first page works without the picture, the picture has earned its place."),
        (Made::Shot, "Invoice 1042", ""),
        (Made::Text, "Text from Coast poster", "AFTER THE LAST LIGHT\nA season of films by the sea\n14 March to 2 May"),
        (Made::Shot, "Palette, evening", ""),
    ]
    .into_iter()
    .enumerate()
    {
        let (id, _) = writer.reserve().unwrap();
        writer
            .commit(&artifacts::Artifact {
                id,
                kind,
                at: now - ((6 - i as u64) * 47 + 3) * 60_000,
                title: title.into(),
                text: text.into(),
                file: None,
                w: 1920,
                h: 1080,
                dur_ms: if kind == Made::Clip { 42_000 } else { 0 },
                parent: None,
                pinned: false,
                source_key: None,
            })
            .unwrap();
    }
    b.shelf.store =
        Some(artifacts::Store::open(root, |path, bytes| std::fs::write(path, bytes)).unwrap());
    b.index_artifacts();
    b.choose_category(SearchCategory::Shelf);
    b.update(1., true);
    b
}
#[test]
fn cards_keep_hits_selection_and_drags_in_step() {
    let root = std::env::temp_dir().join(format!("sable-cards-{}", std::process::id()));
    let mut b = stocked(&root);
    for preview in [false, true] {
        b.preview = preview;
        b.select(0);
        b.update(1., true);
        assert!(b.cards());
        let n = b.columns();
        assert_eq!(n, 3);
        for (i, top, _) in b.rows() {
            let y = top + 20.;
            if (65. ..439.).contains(&y) {
                let x = b.card_left(i) + 12.;
                assert_eq!(b.hit(x, y), Some(Hit::Row(i)));
            }
            // The space between two cards belongs to neither.
            assert_eq!(b.hit(b.card_left(i) - 5., y), None);
        }
        // Down goes to the card underneath, and stops at the last.
        b.step(n as isize);
        assert_eq!(b.search.index(), n);
        for _ in 0..4 {
            b.step(n as isize)
        }
        assert_eq!(b.search.index(), b.search.hits.len() - 1);
        b.update(1., true);
        let last = b.rows().into_iter().last().unwrap();
        assert!(last.1 + b.card_height() <= 439.5, "{}", last.1);
        b.step(1);
        assert_eq!(b.search.index(), b.search.hits.len() - 1);
    }
    // A press that stays put is a click. One that travels lifts the card.
    b.pressed = Some(Hit::Row(1));
    b.press_at = (200., 120.);
    assert_eq!(b.lifted(203., 122.), None);
    assert_eq!(b.lifted(212., 122.), Some(1));
    // A typed query is a list, where nothing lifts.
    b.set("coast");
    b.pressed = Some(Hit::Row(0));
    assert!(!b.cards() && b.lifted(400., 400.).is_none());
    drop(b);
    let _ = std::fs::remove_dir_all(root);
}
