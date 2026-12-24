//! The Dock taken apart: one layer of it at a time, drawn where it stands.
//! The preview in Settings is put together from them, so its row can follow a
//! pointer there and still be what the desktop draws.
use super::*;

/// One layer, in the order they are drawn. A tile is named by its place in
/// the row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    /// The light along the whole upper edge, and the one in it that follows
    /// the pointer.
    Glow,
    Spot,
    /// Dither's light along the foot.
    Shelf,
    Wing,
    /// The light round the tile under the pointer.
    Light(usize),
    Shadow(usize),
    Icon(usize),
    Badge(usize),
    Mark(usize),
    /// The words of the label.
    Name,
}
impl Part {
    fn tile(self) -> Option<(usize, SlotParts)> {
        let none = SlotParts::NONE;
        Some(match self {
            Self::Light(i) => (
                i,
                SlotParts {
                    light: true,
                    ..none
                },
            ),
            Self::Shadow(i) => (
                i,
                SlotParts {
                    shadow: true,
                    ..none
                },
            ),
            Self::Icon(i) => (i, SlotParts { icon: true, ..none }),
            Self::Badge(i) => (
                i,
                SlotParts {
                    badge: true,
                    ..none
                },
            ),
            Self::Mark(i) => (
                i,
                SlotParts {
                    indicator: true,
                    ..none
                },
            ),
            _ => return None,
        })
    }
}
/// The foot a tile stands on, and the middle of its mark.
pub const SHELF: f32 = BASE;

impl Dock {
    /// The box a layer is drawn in, or none where it draws nothing: its left
    /// and top edge, its width and its height.
    pub fn part_box(&self, c: &Canvas, p: Palette, part: Part) -> Option<[f32; 4]> {
        let l = self.layout();
        let (left, right, top) = (l.left, l.right, l.top);
        let around = |x: f32, y: f32, rx: f32, ry: f32| [x - rx, y - ry, 2. * rx, 2. * ry];
        let Some((i, _)) = part.tile() else {
            return match part {
                Part::Glow => Some([left, top - 26., right - left, 54.]),
                Part::Spot => {
                    let inset = self.corner(FLOOR - top);
                    let (at, reach) = self.spot_seat(left + inset, right - inset);
                    Some(around(at, top + 1., reach + 1., 27.))
                }
                Part::Shelf => self
                    .prints(p)
                    .then_some([left, FLOOR - 16., right - left, 16.]),
                Part::Wing => {
                    let start = if self.leading() { left } else { l.divider };
                    let w = self.utility_width();
                    // The hairline is half outside of it.
                    (w > 1.).then_some([start - 1., top, w + 2., FLOOR - top])
                }
                _ => {
                    self.fit_tip(c);
                    let ((x, y, w, h), ..) = self.tip_frame();
                    (!self.tooltip.is_empty()).then_some([x + 5., y, w - 10., h])
                }
            };
        };
        let s = l.slots.iter().find(|s| s.index == i)?;
        let tile = self.apps.get(i.wrapping_sub(self.suite_count()));
        let (x, y, w) = Self::seat(c, s, self.stillness());
        match part {
            Part::Light(_) => {
                let (up, down) = (y - w * 0.26, (y + w * 1.24).max(BASE + 11.));
                Some([s.x - w * 0.78, up, w * 1.56, down - up])
            }
            Part::Shadow(_) => tile.map(|_| around(s.x, BASE - 2., w * 0.62 + 1., w * 0.19 + 1.)),
            Part::Icon(_) if tile.is_some_and(Tile::spacer) => {
                Some([s.x - 2., top, 4., FLOOR - top])
            }
            // A widget throws a shadow of its own, and a lit one has a ring.
            Part::Icon(_) => Some([x - w * 0.16, y - w * 0.1, w * 1.32, w * 1.32]),
            Part::Badge(_) => {
                self.tile_badge(tile?)?;
                let (bx, by, size) = self.badge_seat(c.px, (x, y, w), 1.);
                let half = size * 0.5;
                Some(around(
                    bx + half,
                    by + half,
                    size * 0.84 + 1.,
                    size * 0.84 + 1.,
                ))
            }
            _ => tile.map(|_| around(s.x, MARK, 26., 8.)),
        }
    }
    /// Draw one layer and nothing else.
    pub fn draw_part(&self, c: &Canvas, p: Palette, time: &str, part: Part) {
        let l = self.layout();
        let (left, right, top) = (l.left, l.right, l.top);
        let ctx = self.slot_context(p, top);
        c.inked(p.light, || {
            if let Some((i, parts)) = part.tile() {
                if let Some(s) = l.slots.iter().find(|s| s.index == i) {
                    self.draw_slot(c, p, s, ctx, parts)
                }
                return;
            }
            match part {
                Part::Glow => self.rim_glow(c, (left, right, top), &ctx),
                Part::Spot => self.rim_spot(c, p, (left, right, top), &ctx),
                Part::Shelf => {
                    if self.prints(p) {
                        self.shelf_light(c, p, &l.slots, (left, l.divider, right), &ctx)
                    }
                }
                Part::Wing => self.draw_wing(c, p, time, (left, l.divider, top), &ctx),
                _ => {
                    self.fit_tip(c);
                    self.tip_words(c, p, self.tip_frame().0)
                }
            }
        })
    }
    /// Each instrument, how far its cell is from the wing's start, how wide
    /// it is, and whether something in it moves under the pointer.
    pub fn cells(&self) -> impl Iterator<Item = (WidgetKind, f32, f32, bool)> + '_ {
        let animate = self.prefs.icon_micro_animations;
        self.seats().map(move |s| {
            let moves = s.kind == WidgetKind::Weather || self.runs(s.kind);
            (s.kind, s.x, s.w, animate && moves)
        })
    }
    /// How wide the label of the tile under the pointer is, and its top edge.
    pub fn label_size(&self, c: &Canvas) -> (f32, f32) {
        self.fit_tip(c);
        let ((_, y, w, _), ..) = self.tip_frame();
        (w, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dock() -> Dock {
        let mut d = full_suite();
        d.prefs.dock_shape = DockShape::Rectangular;
        d.prefs.show_clock = true;
        d.prefs.interface_style = InterfaceStyle::Dither;
        d.prefs.material = Material::PitchObsidian;
        let tile = |name: &str, windows| Tile {
            id: name.into(),
            name: name.into(),
            windows,
            ..Default::default()
        };
        d.set_apps(vec![tile("One", 2), tile("Two", 0)]);
        d.update(1., true);
        d
    }
    /// Every layer on its own, one after another, is the whole Dock without
    /// its body and its label's.
    #[test]
    fn the_parts_add_up_to_the_whole() {
        let (r, _) = headless(16, 16).unwrap();
        let mut d = dock();
        let p = Palette::for_preferences(d.prefs.look(SurfaceId::Dock), false, &d.prefs, VIOLET);
        for hover in [None, Some(d.center(4))] {
            d.hover = hover;
            d.update(1., true);
            let l = d.layout();
            // The label is left out: its body is not one of the layers.
            d.tip_alpha = Spring::default();
            let whole = r
                .snapshot(WIDTH, HEIGHT, 1.25, |c| {
                    let at = (&l.slots[..], l.left, l.divider, l.right, l.top, None);
                    c.inked(p.light, || d.contents(c, p, "9:41 AM", at))
                })
                .unwrap();
            let again = r
                .snapshot(WIDTH, HEIGHT, 1.25, |c| {
                    let lay = |part| {
                        // Nothing of a layer is outside its box.
                        if let Some([x, y, w, h]) = d.part_box(c, p, part) {
                            c.clip(x.floor() - 1., y.floor() - 1., w + 3., h + 3., || {
                                d.draw_part(c, p, "9:41 AM", part)
                            })
                        }
                    };
                    for part in [Part::Glow, Part::Spot, Part::Shelf, Part::Wing] {
                        lay(part)
                    }
                    for i in 0..l.slots.len() {
                        for part in [
                            Part::Light,
                            Part::Shadow,
                            Part::Icon,
                            Part::Badge,
                            Part::Mark,
                        ] {
                            lay(part(i))
                        }
                    }
                })
                .unwrap();
            let off = whole.pixels.iter().zip(&again.pixels);
            let each = off.map(|(a, b)| a.abs_diff(*b)).enumerate();
            let (at, most) = each.max_by_key(|(_, off)| *off).unwrap();
            let (x, y) = (at / 4 % whole.width as usize, at / 4 / whole.width as usize);
            assert!(most <= 2, "{hover:?} {most} at {x} {y}");
        }
    }
    #[test]
    fn the_cells_fill_the_wing_and_a_label_fits_its_name() {
        let (r, _) = headless(16, 16).unwrap();
        let mut d = dock();
        let wide: f32 = d.cells().map(|(_, _, w, _)| w).sum();
        assert!(wide > 50. && (wide - d.utility_width()).abs() < 0.01);
        let label = |d: &Dock| {
            let size = std::cell::Cell::new((0., 0.));
            r.snapshot(1., 1., 1., |c| size.set(d.label_size(c)))
                .unwrap();
            size.get()
        };
        d.hover = Some(d.center(4));
        d.update(1., true);
        let short = label(&d);
        d.apps[0].name = "A longer name".into();
        d.update(1., true);
        let long = label(&d);
        assert!(short.0 >= 44. && long.0 > short.0 + 20.);
        assert_eq!(short.1, long.1)
    }
}
