//! The Shelf as Search shows it before anything is typed: a card for each
//! thing on it, with its picture or its first lines, what it is and when it
//! was made. A card can be opened, given its menu, or dragged out as a file.
use super::*;
use artifacts::Kind as Made;

/// The card's corners, its inset round its picture, and the caption under it.
const ROUND: f32 = 12.;
const INSET: f32 = 5.;
const CAPTION: f32 = 41.;
/// How a card lies in the stack before it is dealt, in degrees.
const LIES: [f32; 5] = [-2., 5., -6., 3., -4.];
/// Seconds a card takes to come to rest where it was put down.
const SETTLES: f32 = 0.34;
/// Clear space around the picture of a card that is carried.
const AROUND: f32 = 22.;
const GAP: f32 = 10.;
const EDGE: f32 = 16.;
/// A picture's height against its width. `shelf::CARD` is cut to it.
const SHAPE: f32 = 0.5;
/// How far the pointer moves with a card held before the card lifts.
const LIFT: f32 = 6.;

/// The cards in motion.
pub(super) struct Deck {
    /// The stack opening: nought while it is one, and one once every card is
    /// in its place.
    fan: Spring,
    /// A card that was just put down, for how long, and whether it is new.
    landed: Option<(u64, f32, bool)>,
    /// The newest thing the cards have shown, so a newer one is seen to land.
    newest: Option<u64>,
    /// The card that is being carried. Its place waits for it.
    carried: Option<u64>,
}
impl Default for Deck {
    fn default() -> Self {
        Self {
            fan: Spring::new(1.),
            landed: None,
            newest: None,
            carried: None,
        }
    }
}
impl Deck {
    /// Gather the cards into a stack, to be dealt out of it.
    pub(super) fn stack(&mut self) {
        self.fan = Spring::default()
    }
    pub(super) fn pick_up(&mut self, id: u64) {
        self.carried = Some(id);
        self.landed = None
    }
    /// The card is let go of. It settles back where it is still kept.
    pub(super) fn put_down(&mut self) {
        self.landed = self.carried.take().map(|id| (id, 0., false))
    }
    /// How far card `i` is from its place in the stack to its own.
    fn dealt(&self, i: usize) -> f32 {
        if self.fan.x >= 1. {
            return 1.;
        }
        // They leave the stack one after another, and all are down by the end.
        let late = 0.045 * i.min(8) as f32;
        let t = ((self.fan.x - late) / (1. - late)).clamp(0., 1.);
        t * t * (3. - 2. * t)
    }
}
impl Launcher {
    /// Move the deck on. True while a card is on its way.
    pub(super) fn step_deck(&mut self, dt: f32, instant: bool) -> bool {
        let shown = self.cards();
        let newest = self
            .shelf
            .store
            .as_ref()
            .and_then(|s| s.rows().find(|a| a.kind != Made::File))
            .map(|a| a.id);
        let deck = &mut self.deck;
        let mut moving = deck.fan.x < 1. && deck.fan.step(1., 17., dt, instant);
        // The last hundredth of the way is less than a pixel.
        if deck.fan.x > 0.99 {
            deck.fan = Spring::new(1.)
        }
        if shown && deck.fan.x >= 1. && newest != deck.newest {
            // What was taken off the Shelf leaves an older one the newest.
            let came = deck.newest.is_some_and(|was| newest > Some(was));
            deck.landed = newest.filter(|_| came && !instant).map(|id| (id, 0., true));
            deck.newest = newest
        }
        if let Some((_, age, new)) = &mut deck.landed {
            *age += dt;
            let whole = if *new { RIPPLE } else { SETTLES };
            if instant || *age >= whole {
                deck.landed = None
            } else {
                moving = true
            }
        }
        moving
    }
    /// The card of `id` leaves its place, or is back from wherever it was.
    pub fn carry_card(&mut self, id: Option<u64>) {
        match id {
            Some(id) => self.deck.pick_up(id),
            None => self.deck.put_down(),
        }
    }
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
    pub(super) fn card_width(&self) -> f32 {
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
    /// The things on show whose pictures are wanted: every card, or the best
    /// match alone while something is typed.
    pub fn card_wants(&self) -> Vec<u64> {
        let all = self.cards();
        if !all && !self.leads() {
            return vec![];
        }
        self.visible()
            .filter(|p| all || p.form == Form::Lead)
            .filter_map(|p| self.artifact(self.search.entry(self.search.hits[p.i].id)?))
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
        let one = |i: usize, y: f32| {
            let Some(a) = self
                .search
                .entry(self.search.hits[i].id)
                .and_then(|e| self.artifact(e))
            else {
                return;
            };
            let (x, t) = (self.card_left(i), self.deck.dealt(i));
            let hot = self.hover.amount(Hit::Row(i)) * t;
            if self.deck.carried == Some(a.id) {
                return self.gap(c, a, (x, y, w, h), p);
            }
            // A card rises to the pointer and gives a little while it is held.
            let held = self.pressed == Some(Hit::Row(i));
            let (mut rise, mut size) = (3. * hot, if held { 0.985 } else { 1. });
            let landed = self.deck.landed.filter(|l| l.0 == a.id);
            if let Some((_, age, _)) = landed {
                // It comes down the last of the way, and is still.
                let left = 1. - (age / SETTLES).min(1.);
                rise += 10. * left * left * left;
                size += 0.035 * left * left * left
            }
            let (dx, dy) = (
                (self.card_left(0) - x) * (1. - t),
                (self.card_top(0) - self.scroll.x - y) * (1. - t),
            );
            let turn = LIES[i % LIES.len()] * (1. - t);
            let (cx, cy) = (x + w / 2., y + h / 2.);
            // On its way it may lie over another, and has a sheet of its own.
            let loose = ((1. - t) * 4.).min(1.);
            let draw = || {
                c.stretch(cx, cy, size, size, || {
                    c.local(x, y - rise, 1., || {
                        self.ground(c, (w, h), hot.max(0.8 * loose), loose, p);
                        self.card(c, a, (w, h), hot, p);
                        if let Some((_, age, true)) = landed {
                            let at = (w / 2., h / 2.);
                            let area = (0., 0., w, h);
                            c.success_ripple(at, area, ROUND, age / RIPPLE, self.hue, p)
                        }
                    })
                })
            };
            // The ones under the first few of a stack cannot be told apart.
            let depth = if i < 4 { 1. } else { (t * 3.).min(1.) };
            c.fade(self.edge(y, h).max(0.12) * depth, || {
                if t < 1. {
                    c.local(dx, dy, 1., || c.rotated(turn, cx, cy, draw))
                } else {
                    draw()
                }
            })
        };
        if self.deck.fan.x < 1. {
            // The first card lies on top of the stack.
            let places: Vec<_> = self.visible().map(|p| (p.i, p.y)).collect();
            places.into_iter().rev().for_each(|(i, y)| one(i, y))
        } else {
            self.visible().for_each(|p| one(p.i, p.y))
        }
        // One ring for the selection, which glides from card to card.
        let (x, y) = (self.plate.x.x, self.plate.y.x - self.scroll.x);
        let ink = if p.contrast { WHITE } else { self.hue };
        let whole = self.deck.fan.x * self.deck.fan.x;
        c.fade(self.edge(y, h).max(0.12) * whole, || {
            c.ring(x - 2., y - 2., w + 4., h + 4., ROUND + 2., ink, 0.24, 2.);
            c.ring(x, y, w, h, ROUND, ink, 1., 1.5)
        })
    }
    /// What a card stands on: its shadow as it rises, and a sheet of its own
    /// where another card may lie under it.
    fn ground(&self, c: &Canvas, (w, h): (f32, f32), rise: f32, sheet: f32, p: Palette) {
        if p.style == InterfaceStyle::Sable && !p.contrast && rise > 0. {
            c.fade(0.55 * rise, || c.shadow(0., 0., w, h, ROUND, 9.))
        }
        if sheet > 0. {
            let face = if p.light { 0xeeeef4 } else { 0x1a1a20 };
            c.inked(false, || c.fill(0., 0., w, h, ROUND, face, sheet))
        }
    }
    /// The place of a card that is being carried: its outline, and what it is.
    fn gap(
        &self,
        c: &Canvas,
        a: &artifacts::Artifact,
        (x, y, w, h): (f32, f32, f32, f32),
        p: Palette,
    ) {
        let (half, quiet) = (c.px / 2., p.secondary_ink());
        let (l, t) = (x + half, y + half);
        c.dashed(l, t, w - c.px, h - c.px, ROUND, WHITE, 0.55, 0.);
        let base = y + h - CAPTION;
        c.text(&a.title, x + 11., base + 14., w - 22., 12.5, 1, quiet)
    }
    /// Card `i` as it looks in the hand, with clear space around it, and
    /// where in the picture the pointer holds it.
    pub fn card_in_hand(
        &self,
        r: &Renderer,
        i: usize,
        scale: f32,
        p: Palette,
    ) -> Option<(Arc<Image>, (i32, i32))> {
        let a = self.artifact(self.search.entry(self.search.hits.get(i)?.id)?)?;
        let (w, h) = (self.card_width(), self.card_height());
        let (x, y) = (self.card_left(i), self.card_top(i) - self.scroll.x);
        let size = (w + 2. * AROUND, h + 2. * AROUND);
        let image = r.snapshot(size.0, size.1, scale, |c| {
            // Only a sheet of glass is turned: print and plain faces keep to
            // their grid.
            let turn = if p.style == InterfaceStyle::Sable {
                -2.
            } else {
                0.
            };
            c.rotated(turn, size.0 / 2., size.1 / 2., || {
                c.local(AROUND, AROUND, 1., || {
                    c.fade(0.8, || c.shadow(0., 0., w, h, ROUND, 14.));
                    let _own = c.pale_scope(p.light);
                    self.ground(c, (w, h), 0., 1., p);
                    self.card(c, a, (w, h), 1., p)
                })
            })
        });
        let at =
            |press: f32, card: f32, long: f32| ((press - card).clamp(0., long) + AROUND) * scale;
        let grip = (
            at(self.press_at.0, x, w).round() as i32,
            at(self.press_at.1, y, h).round() as i32,
        );
        Some((Arc::new(image.ok()?), grip))
    }
    fn card(&self, c: &Canvas, a: &artifacts::Artifact, (w, h): (f32, f32), hot: f32, p: Palette) {
        let secondary = p.secondary_ink();
        c.fill(0., 0., w, h, ROUND, WHITE, 0.05 + 0.035 * hot);
        let edge = if p.contrast { 0.45 } else { 0.09 + 0.09 * hot };
        c.ring(0., 0., w, h, ROUND, WHITE, edge, c.px);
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
        // The picture's corners follow the card's.
        let r = concentric(ROUND, INSET);
        if let Some(img) = picture {
            c.inked(false, || {
                c.rounded_image_arc(img, 0., 0., w, h, r, false);
                c.ring(0., 0., w, h, r, WHITE, 0.14, c.px)
            })
        } else {
            c.well(0., 0., w, h, r);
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
        let open = self.deck.fan.x;
        for (turn, dx, glyph) in [
            (-11. * open, -66. * open, Glyph::Wave),
            (11. * open, 66. * open, Glyph::Reply),
            (0., 0., Glyph::Image),
        ] {
            c.rotated(turn, mid + dx, 250., || {
                let front = glyph == Glyph::Image;
                let (x, y) = (mid + dx - 48., 138. - if front { 10. } else { 0. });
                let skin = p.lifted();
                c.inked(skin.light, || {
                    c.shadow(x, y, 96., 74., 11., 9.);
                    let face = if skin.light { 0xf6f6fa } else { 0x212128 };
                    c.inked(false, || c.fill(x, y, 96., 74., 11., face, 1.));
                    c.ring(x, y, 96., 74., 11., WHITE, 0.2, c.px);
                    let ink = if front { WHITE } else { p.secondary_ink() };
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
impl Launcher {
    /// Show the newest card as if it had just come.
    pub(super) fn shelf_lands(&mut self) {
        self.deck.newest = Some(0)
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
    // The first look at the Shelf shows nothing landing. What comes after it
    // does, once, and then the cards keep still.
    let first = b.shelf.store.as_ref().unwrap().rows().next().unwrap().id;
    assert!(b.deck.landed.is_none() && b.deck.newest == Some(first));
    b.deck.newest = Some(first - 1);
    assert!(b.update(1. / 60., false));
    assert_eq!(b.deck.landed.map(|l| (l.0, l.2)), Some((first, true)));
    let frames = (0..200).take_while(|_| b.update(1. / 60., false)).count();
    assert!(frames < 60 && b.deck.landed.is_none(), "{frames}");
    // Every card has left the stack when it is open, whatever its number.
    b.deck.stack();
    assert_eq!(b.deck.dealt(0), 0.);
    while b.update(1. / 60., false) {}
    assert_eq!((b.deck.dealt(0), b.deck.dealt(40)), (1., 1.));
    // A card in the hand is held where it was pressed.
    let (r, _) = headless(1, 1).unwrap();
    b.press_at = (b.card_left(1) + 30., b.card_top(1) - b.scroll.x + 12.);
    let p = Palette::of(Look::default(), true);
    let (image, grip) = b.card_in_hand(&r, 1, 2., p).unwrap();
    assert_eq!(grip, (104, 68));
    let wide = (b.card_width() + 2. * AROUND) * 2.;
    assert!((image.width as f32 - wide).abs() < 1.);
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
