//! The Side Notch as the pictures in `scenes` use it: set up from the
//! preferences as the shell does it, and told what to do.
use super::*;

/// How large its window is.
pub const ROOM: (f32, f32) = (W + 44., TALLEST);

/// The surface it stands on: the Notch's own, thick enough for small words.
pub fn skin(notch: Palette) -> Palette {
    reading(notch)
}
impl Side {
    /// A closed one at rest, with this work in it.
    pub fn cast(
        r: &Renderer,
        p: &Preferences,
        (palette, hue): (&Palette, u32),
        items: Vec<Item>,
        now_ms: u64,
    ) -> Self {
        let wide = p.side_notch_width as f32;
        let mut n = Self {
            items,
            panel: wide,
            asked: wide,
            room: wide,
            pull: Spring::new(wide),
            limit: p.side_notch_rows as usize,
            away: false,
            reveal: Spring::new(1.),
            now_ms,
            time: 0.42,
            ..Default::default()
        };
        n.wear(p, palette, hue, false);
        n.learn(r);
        n.update(0., true);
        n
    }
    pub fn told(&mut self, items: Vec<Item>) {
        self.set_items(items);
    }
    pub fn pull_out(&mut self, view: SideView) {
        self.turn_to(view);
        self.links = views::preview(view);
        self.lay()
    }
    /// The middle of what can be pressed, from the corner of its window.
    pub fn spot(&self, hit: Hit) -> Option<(f32, f32)> {
        let ((left, top, ..), (x, y, w, h)) = (self.shape(), self.target_box(hit)?);
        Some((left + x + w / 2., top + y + h / 2.))
    }
}
