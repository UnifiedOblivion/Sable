//! Where each result stands. Drawing, clicks and the keyboard all read it
//! from here. In a list the best match leads and stands larger than the
//! rest. With nothing typed, what was used last stands on a stage as tiles,
//! with the quick controls two abreast under them.
use super::*;

/// The list box, between the field and the foot.
pub(super) const TOP: f32 = 65.;
pub(super) const END: f32 = 439.;
/// A place's inset from the panel's edge.
pub(super) const EDGE: f32 = 16.;
/// The most tiles that stand on the stage.
pub(super) const TILES: usize = 7;
const TILE: f32 = 96.;
/// Between a group of tiles and the next.
const PART: f32 = 12.;
const CONTROL: f32 = 48.;
const GAP: f32 = 8.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Form {
    Row,
    /// The best match, which Enter opens.
    Lead,
    /// An app or a command on the stage.
    Tile,
    /// A quick control on the stage.
    Control,
    /// A thing on the Shelf.
    Card,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Place {
    pub i: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// A heading stands above it.
    pub head: bool,
    pub form: Form,
}
impl Place {
    pub fn holds(&self, x: f32, y: f32) -> bool {
        (self.x..self.x + self.w).contains(&x) && (self.y..self.y + self.h).contains(&y)
    }
    fn middle(&self) -> f32 {
        self.x + self.w / 2.
    }
}
/// The names of the groups that stand as tiles.
fn on_stage(section: &str) -> bool {
    matches!(section, "SUGGESTED" | "RECENTLY OPENED" | "RUNNING")
}

impl Launcher {
    /// Nothing has been typed, so Search shows what is at hand.
    pub fn stage(&self) -> bool {
        self.streamlined()
            && self.query.is_empty()
            && self.category == SearchCategory::All
            && !self.sections.is_empty()
    }
    /// The first result stands larger than the rest.
    pub(super) fn leads(&self) -> bool {
        self.streamlined() && !self.query.trim().is_empty()
    }
    /// How many results stand as tiles, and in how many groups.
    fn tiles(&self) -> (usize, usize) {
        if !self.stage() {
            return (0, 0);
        }
        let count = self.sections.iter().take_while(|s| on_stage(s)).count();
        let parts = self.sections[..count].chunk_by(|a, b| a == b).count();
        (count, parts)
    }
    fn lead_height(&self) -> f32 {
        match self.prefs.launcher_density {
            LauncherDensity::Comfortable => 72.,
            LauncherDensity::Compact => 56.,
        }
    }
    pub(super) fn places(&self) -> impl Iterator<Item = Place> + '_ {
        let (cards, stage, leads) = (self.cards(), self.stage(), self.leads());
        let (row, lead) = (self.row_height(), self.lead_height());
        let (left, (tiles, parts)) = (self.left(), self.tiles());
        let room = left - 2. * EDGE;
        // Tiles share the width, and a few of them do not spread over it.
        let gaps = parts.saturating_sub(1) as f32 * PART;
        let tile = ((room - gaps) / tiles.max(5) as f32).min(TILE);
        let half = (room - GAP) / 2.;
        let head_room = if self.streamlined() { 28. } else { 24. };
        let (mut x, mut y) = (EDGE, 68.);
        let (mut last, mut second) = (None, false);
        self.search.hits.iter().enumerate().map(move |(i, h)| {
            if cards {
                return Place {
                    i,
                    x: self.card_left(i),
                    y: self.card_top(i),
                    w: self.card_width(),
                    h: self.card_height(),
                    head: false,
                    form: Form::Card,
                };
            }
            let kind = self.search.entry(h.id).unwrap().kind;
            let head = if self.sections.is_empty() {
                last != Some(kind) || (leads && i == 1)
            } else {
                i == 0 || self.sections[i] != self.sections[i - 1]
            };
            last = Some(kind);
            if leads && i == 0 {
                y = 72. + lead;
                return Place {
                    i,
                    x: 12.,
                    y: 72.,
                    w: left - 24.,
                    h: lead,
                    head: false,
                    form: Form::Lead,
                };
            }
            if i < tiles {
                if head {
                    x += if i > 0 { PART } else { 0. }
                }
                let at = x;
                x += tile;
                if i + 1 == tiles {
                    y += head_room + TILE
                }
                return Place {
                    i,
                    x: at,
                    y: 68. + head_room,
                    w: tile,
                    h: TILE,
                    head,
                    form: Form::Tile,
                };
            }
            // A row left half full is still a row to whatever comes next.
            if head {
                y += if second { CONTROL + GAP } else { 0. } + head_room;
                second = false
            }
            if stage && self.sections[i] == "QUICK CONTROLS" {
                let place = Place {
                    i,
                    x: EDGE + if second { half + GAP } else { 0. },
                    y,
                    w: half,
                    h: CONTROL,
                    head,
                    form: Form::Control,
                };
                y += if second { CONTROL + GAP } else { 0. };
                second = !second;
                return place;
            }
            let top = y;
            y += row;
            Place {
                i,
                x: 12.,
                y: top,
                w: left - 24.,
                h: row,
                head,
                form: Form::Row,
            }
        })
    }
    pub(super) fn place(&self, i: usize) -> Option<Place> {
        self.places().nth(i)
    }
    /// The places in the list box now, moved by how far it is scrolled.
    pub(super) fn visible(&self) -> impl Iterator<Item = Place> + '_ {
        self.places()
            .map(|p| Place {
                y: p.y - self.scroll.x,
                ..p
            })
            .take_while(|p| p.y < 463.)
            .filter(|p| p.y + p.h > TOP)
    }
    pub(super) fn place_at(&self, x: f32, y: f32) -> Option<Place> {
        self.visible().find(|p| p.holds(x, y))
    }
    /// The left and right arrows move the selection and not the caret:
    /// nothing is typed, and what is chosen has something beside it.
    pub fn sideways(&self) -> bool {
        self.cards()
            || (self.stage()
                && self
                    .place(self.search.index())
                    .is_some_and(|p| matches!(p.form, Form::Tile | Form::Control)))
    }
    /// Move the selection one place across or one down. It goes round from
    /// the last to the first, and across it stays among its own.
    pub fn go(&mut self, across: isize, down: isize) {
        let n = self.search.hits.len() as isize;
        if n == 0 {
            return;
        }
        if self.cards() {
            return self.step(across + down * self.columns() as isize);
        }
        let at = self.search.index();
        let to = if self.stage() {
            let Some(from) = self.place(at) else { return };
            if down == 0 {
                self.place(at.saturating_add_signed(across))
                    .filter(|p| p.form == from.form)
                    .map_or(at, |p| p.i)
            } else {
                self.below(from, down)
            }
        } else {
            (at as isize + down).rem_euclid(n) as usize
        };
        if to != at {
            self.select(to)
        }
    }
    /// The nearest place under this one, or over it, and the far end of the
    /// list from there.
    fn below(&self, from: Place, down: isize) -> usize {
        let ahead = |p: &Place| (p.y - from.y) * down as f32 > 1.;
        let nearest = |a: &Place, b: &Place| {
            let far = |p: &Place| ((p.y - from.y).abs(), (p.middle() - from.middle()).abs());
            let (a, b) = (far(a), far(b));
            a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
        };
        self.places().filter(ahead).min_by(nearest).map_or(
            if down > 0 {
                0
            } else {
                self.search.hits.len() - 1
            },
            |p| p.i,
        )
    }
    /// Set the stage: what is suggested, what was opened last and what is
    /// running, each once, in as many tiles as there is room for.
    pub(super) fn set_stage(&mut self) {
        if !self.stage() {
            return;
        }
        let count = self.sections.iter().take_while(|s| on_stage(s)).count();
        let mut seen: Vec<(u32, &'static str)> = Vec::with_capacity(TILES);
        let first = self.search.hits[..count].iter().map(|h| h.id);
        let first: Vec<_> = first.zip(self.sections[..count].iter().copied()).collect();
        let running = self.inventory.apps.iter().enumerate();
        let running = running
            .filter(|(_, a)| !a.windows.is_empty())
            .map(|(i, _)| (i as u32, "RUNNING"));
        for (id, name) in first.into_iter().chain(running) {
            let known = self.search.entry(id).is_some();
            if known && seen.len() < TILES && !seen.iter().any(|s| s.0 == id) {
                seen.push((id, name))
            }
        }
        let hits = seen.iter().map(|s| search::Hit { id: s.0, score: 0 });
        self.search.hits.splice(..count, hits);
        self.sections.splice(..count, seen.iter().map(|s| s.1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn home() -> Launcher {
        let mut b = Launcher::new(true);
        let apps = (0..12)
            .map(|i| Application {
                id: format!("app-{i}"),
                name: format!("Studio {i:02}"),
                windows: if i < 9 { vec![(1, 1)] } else { vec![] },
                ..Default::default()
            })
            .collect();
        b.install(Inventory {
            apps,
            ..Default::default()
        });
        for (i, state) in ["On", "On", "On", "72%"].into_iter().enumerate() {
            b.states[i] = state.into()
        }
        b.states[9] = "64%".into();
        b.set("");
        b.update(1., true);
        b
    }
    #[test]
    fn the_stage_shows_each_thing_once_and_stays_in_the_panel() {
        let mut b = home();
        for (preview, width) in [(false, 390), (true, 390), (true, 490)] {
            b.preview = preview;
            b.prefs.preview_width = width;
            let tiles: Vec<_> = b.places().filter(|p| p.form == Form::Tile).collect();
            assert_eq!(tiles.len(), TILES);
            let mut ids: Vec<_> = tiles.iter().map(|p| b.search.hits[p.i].id).collect();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), TILES);
            for pair in tiles.windows(2) {
                assert!(pair[1].x + 0.01 >= pair[0].x + pair[0].w)
            }
            let last = tiles.last().unwrap();
            assert!(last.x + last.w <= b.left() - EDGE + 0.01, "{last:?}");
            // Every place on show is clicked where it is drawn.
            for p in b.visible() {
                let (x, y) = (p.x + 4., p.y + p.h / 2.);
                if (TOP..END).contains(&y) {
                    assert_eq!(b.hit(x, y), Some(Hit::Row(p.i)), "{p:?}")
                }
            }
        }
    }
    #[test]
    fn the_arrows_go_to_what_is_beside_and_below() {
        let mut b = home();
        assert!(b.sideways());
        b.go(1, 0);
        b.go(1, 0);
        assert_eq!(b.search.index(), 2);
        // Down from the tiles is the control under them, then the next row.
        b.go(0, 1);
        let at = b.place(b.search.index()).unwrap();
        assert_eq!(at.form, Form::Control);
        b.go(1, 0);
        assert_eq!(b.search.index(), at.i + 1);
        let form = |b: &Launcher| b.place(b.search.index()).unwrap().form;
        while form(&b) == Form::Control {
            b.go(0, 1)
        }
        assert_eq!(form(&b), Form::Row);
        // In the list the arrows belong to the caret again.
        assert!(!b.sideways());
        while form(&b) != Form::Tile {
            let at = b.search.index();
            b.go(0, -1);
            assert!(b.search.index() < at)
        }
        // Up from the first is the last, and down from there the first.
        b.go(0, -1);
        assert_eq!(b.search.index(), b.search.hits.len() - 1);
        b.go(0, 1);
        assert_eq!(b.search.index(), 0);
    }
    #[test]
    fn the_best_match_leads_and_the_rest_keep_one_pitch() {
        let mut b = home();
        b.set("studio");
        let places: Vec<_> = b.places().collect();
        assert_eq!((places[0].form, places[0].h), (Form::Lead, 72.));
        assert!(places[1].head && places[1..].iter().all(|p| p.form == Form::Row));
        assert!(places[2].y - places[1].y == b.row_height());
        b.prefs.search_layout = SearchLayout::Classic;
        assert!(b.places().all(|p| p.form == Form::Row) && !b.stage());
    }
}
