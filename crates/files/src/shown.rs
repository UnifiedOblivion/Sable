//! Pictures of files in the places of their icons: which ones are still to be
//! asked for, the nearest first, how each comes in, and which are let go.
use crate::{Files, Folder, Iconless, Pane, Rect, Shape};
use platform_win::listing::{Listing, AWAY, FOLDER};
use render::Image;
use std::{ops::Range, sync::Arc};

/// A picture that comes late takes so long to be all there. Its icon goes
/// meanwhile, and nothing moves.
const FADE: f64 = 0.12;

/// What is known of the picture of one file.
#[derive(Clone)]
pub struct Picture {
    /// None says that there is none.
    pub image: Option<Arc<Image>>,
    /// The longest edge it was asked for with. Nought once the file is
    /// another one: the old picture stands there until the new one comes.
    px: u32,
    /// When it came, for one that was not there with its folder.
    came: Option<f64>,
    /// The time and the size its file had.
    of: (i64, u64),
    pub(crate) ground: Ground,
}
/// What a picture shows of whatever it lies on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Ground {
    /// Nothing.
    #[default]
    Covered,
    /// Some of it, and it is seen on any.
    Seen,
    /// It is as good as black, or white, with clear parts: a drawing that is
    /// lost on a sheet of the same colour.
    UnderDark,
    UnderLight,
}
impl Ground {
    pub fn of(image: &Image) -> Self {
        let all = image.pixels.as_chunks::<4>().0;
        // A few thousand of them tell as much as all.
        let step = (all.len() / 4096).max(1) | 1;
        let (mut clear, mut light, mut n) = (false, 0, 0);
        for p in all.iter().step_by(step) {
            clear |= p[3] < 250;
            if p[3] > 160 {
                let [b, g, r] = [p[0], p[1], p[2]].map(u32::from);
                light += (r * 3 + g * 6 + b) / 10 * 255 / u32::from(p[3]);
                n += 1
            }
        }
        match light / u32::max(n, 1) {
            _ if !clear => Self::Covered,
            0..=60 => Self::UnderDark,
            215.. => Self::UnderLight,
            _ => Self::Seen,
        }
    }
}
impl Picture {
    /// One that has just come, for a file in a list.
    pub(crate) fn of(
        list: &Listing,
        entry: u32,
        px: u32,
        image: &Option<Arc<Image>>,
        came: Option<f64>,
    ) -> Self {
        Self {
            image: image.clone(),
            px,
            came,
            of: (list.time(entry as usize), list.size(entry as usize)),
            ground: image.as_ref().map_or(Ground::Seen, |i| Ground::of(i)),
        }
    }
    /// How much of it is seen by now.
    pub(crate) fn part(&self, now: f64) -> f32 {
        let since = |came: f64| ((now - came) / FADE).clamp(0., 1.) as f32;
        self.came.map_or(1., since)
    }
    /// Where it stands in its square, a unit being so many pixels. While one
    /// of another size is on its way, this one stands in for it.
    pub(crate) fn place(&self, square: Rect, scale: f32) -> Option<Rect> {
        let image = self.image.as_ref()?;
        let edge = square.w * scale;
        let long = image.width.max(image.height) as f32;
        let k = if self.px == 0 || self.px as f32 == edge.round() {
            1.
        } else {
            edge / self.px as f32
        };
        let k = k.min(edge.round() / long) / scale;
        let (w, h) = (image.width as f32 * k, image.height as f32 * k);
        // On whole pixels, or it would not be sharp.
        let whole = |v: f32| (v * scale).round() / scale;
        let (x, y) = (
            square.x + (square.w - w) / 2.,
            square.y + (square.h - h) / 2.,
        );
        Some(Rect::new(whole(x), whole(y), w, h))
    }
}
impl Shape {
    /// The longest edge of a picture in pixels. The smallest icons are too
    /// small for one.
    pub fn picture(self, scale: f32) -> Option<u32> {
        match self {
            Self::Icons(size) if size >= 48 => Some((f32::from(size) * scale).round() as u32),
            _ => None,
        }
    }
}
impl Folder {
    /// The files are others now. Each keeps its picture, and one that was
    /// written since is asked for again.
    pub(crate) fn check_pictures(&mut self) {
        for (entry, p) in &mut self.pictures {
            let i = *entry as usize;
            if p.of != (self.list.time(i), self.list.size(i)) {
                p.px = 0
            }
        }
    }
    /// Those far from here are let go.
    fn keep_near(&mut self, near: Range<usize>) {
        // As many as are kept anyway cost nothing to look through.
        if self.pictures.len() <= near.len() {
            return;
        }
        let rows = &self.rows[near.start.min(self.rows.len())..near.end.min(self.rows.len())];
        let mut kept = std::collections::HashMap::with_capacity(rows.len());
        for entry in rows {
            kept.extend(self.pictures.remove(entry).map(|p| (*entry, p)))
        }
        self.pictures = kept
    }
}
/// Which way a pane is scrolled, and how fast.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Drift {
    /// Where it was when it was last looked at, and when.
    top: f64,
    at: f64,
    /// Units in a second.
    speed: f64,
    down: bool,
}
/// What will be in sight for less than this is not worth a picture.
const STAYS: f64 = 0.15;
/// It stands still when nothing has moved for this long.
const STILL: f64 = 0.05;
impl Default for Drift {
    fn default() -> Self {
        Self {
            top: 0.,
            at: 0.,
            speed: 0.,
            down: true,
        }
    }
}
impl Drift {
    /// Of a folder that has just come, and is not moved.
    pub fn from(top: f64) -> Self {
        Self {
            top,
            ..Self::default()
        }
    }
    pub fn follow(&mut self, top: f64, now: f64) {
        let (by, dt) = (top - self.top, now - self.at);
        if by != 0. {
            self.down = by > 0.
        }
        if dt > 0. {
            // One picture may come late, and the next one early.
            let new = 1. - (-dt / STILL).exp();
            self.speed += (by / dt - self.speed) * new;
            if self.speed.abs() < 1. || by == 0. && dt > STILL * 0.8 {
                self.speed = 0.
            }
            self.at = now
        }
        self.top = top
    }
    /// How long something stays in sight, a view so high, that is so far down
    /// in it.
    fn stays(&self, y: f64, high: f64) -> f64 {
        if self.speed == 0. {
            return f64::INFINITY;
        }
        let left = if self.speed > 0. { y } else { high - y };
        left / self.speed.abs()
    }
    pub fn wakes(&self, now: f64) -> Option<f64> {
        (self.speed != 0.).then_some(now + STILL)
    }
}
impl Files {
    /// Files whose picture is not there, by pane: those in sight from the top
    /// down, and then a page in the direction it is scrolled. What only
    /// passes by is not `worth` it.
    pub fn pictureless(&self, worth: bool) -> Vec<Iconless> {
        let shared = self.shared.borrow();
        if !shared.choices.pictures {
            return vec![];
        }
        // The sheet lies over the files, so what it compares goes first.
        let mut all: Vec<_> = self.unseen_of_ledger().into_iter().collect();
        for (i, (pane, l)) in self.panes().iter().zip(&self.layout.panes).enumerate() {
            let (Some(f), Some(px)) = (&pane.folder, pane.shape.picture(self.scale)) else {
                continue;
            };
            if !shared.may_look(&f.path) {
                continue;
            }
            let page = l.rows.len();
            let drift = pane.drift;
            let next = if drift.down {
                l.rows.end..l.rows.end + page
            } else {
                l.rows.start.saturating_sub(page)..l.rows.start
            };
            let high = l.list.h as f64;
            // At this pace the next page is here before its pictures are.
            let next = if worth && drift.stays(high / 2., high) < STAYS * 2. {
                0..0
            } else {
                next
            };
            let passes = |row: &usize| {
                let middle = self.place(i, *row).mid() - l.list.y;
                worth && drift.stays(middle as f64, high) < STAYS
            };
            let wanted = |entry: &u32| {
                let i = *entry as usize;
                let there = f.pictures.get(entry);
                // What is online only is not fetched for its picture.
                !f.list.is(i, FOLDER)
                    && !f.list.is(i, AWAY)
                    && there.is_none_or(|p| p.px == 0 || p.image.is_some() && p.px != px)
                    && !shared.bare.contains(f.list.extension(f.list.kind(i)))
            };
            let rows = l.rows.clone().filter(|r| !passes(r)).chain(next);
            let files: Vec<_> = rows
                .filter_map(|r| f.entry(r))
                .filter(wanted)
                .map(|entry| (entry, f.lies_at(entry)))
                .collect();
            if !files.is_empty() {
                let list = f.list.clone();
                all.push(Iconless { list, px, files })
            }
        }
        all
    }
    /// The picture of a file, made for this size. None says that it has none.
    /// One that is there before its folder is drawn is all there `at_once`.
    /// False where nothing in sight looks otherwise for it.
    pub fn picture(
        &mut self,
        (list, entry, px): &(Arc<Listing>, u32, u32),
        image: &Option<Arc<Image>>,
        at_once: bool,
    ) -> bool {
        let came = (self.motion && !at_once).then_some(self.now);
        if self.picture_of_ledger(list, *entry, *px, image, came) {
            return true;
        }
        let is_it = |p: &Pane| p.list().is_some_and(|l| Arc::ptr_eq(l, list));
        let here = self.panes().iter().position(is_it);
        let in_sight = here.is_some_and(|i| {
            let folder = self.panes()[i].folder.as_ref();
            let mut rows = self.layout.panes.get(i).map_or(0..0, |l| l.rows.clone());
            folder.is_some_and(|f| rows.any(|r| f.entry(r) == Some(*entry)))
        });
        let scale = self.scale;
        let Some(pane) = self.every_pane().find(|p| is_it(p)) else {
            return false;
        };
        let wanted = pane.shape.picture(scale) == Some(*px);
        let Some(f) = pane.folder.as_mut().filter(|_| wanted) else {
            return false;
        };
        let old = f.pictures.get(entry).filter(|p| p.image.is_some());
        // One that takes the place of another is there at once.
        let came = old.map_or(came, |old| old.came);
        let picture = Picture::of(&f.list, *entry, *px, image, came);
        let news = in_sight && (old.is_some() || image.is_some());
        if let Some(came) = picture.came.filter(|_| news) {
            pane.fades = pane.fades.max(came + FADE)
        }
        f.pictures.insert(*entry, picture);
        news
    }
    /// Let go of the pictures nobody is near. With nothing in sight, that is
    /// all of them.
    pub fn drop_pictures(&mut self, in_sight: bool) {
        let rows: Vec<_> = self.layout.panes.iter().map(|l| l.rows.clone()).collect();
        let here = self.tab;
        for (t, tab) in self.tabs.iter_mut().enumerate() {
            for (i, pane) in tab.panes.iter_mut().enumerate() {
                let Some(f) = &mut pane.folder else { continue };
                match rows.get(i).filter(|_| t == here && in_sight) {
                    Some(rows) => f.keep_near(rows.clone()),
                    None => f.pictures = Default::default(),
                }
            }
        }
    }
    /// The same while it is scrolled: a page more stays, both ways.
    pub(crate) fn tidy_pictures(&mut self) {
        let rows: Vec<_> = self.layout.panes.iter().map(|l| l.rows.clone()).collect();
        for (pane, rows) in self.panes_mut().iter_mut().zip(rows) {
            if let Some(f) = &mut pane.folder {
                let page = rows.len();
                f.keep_near(rows.start.saturating_sub(page)..rows.end + page)
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{tests::*, Deed, Key};

    /// A picture in one colour, all of it as solid as that.
    pub fn plain(w: u32, h: u32, bgra: [u8; 4]) -> Option<Arc<Image>> {
        Some(Arc::new(Image {
            width: w,
            height: h,
            pixels: bgra.repeat((w * h) as usize),
        }))
    }
    fn stage(n: usize) -> Stage {
        let mut s = Stage::new();
        let names: Vec<String> = (0..n).map(|i| format!("file {i:05}.jpg")).collect();
        let files: Vec<_> = names.iter().map(|n| (n.as_str(), 1, 1, 0)).collect();
        s.show(r"C:\work", &files);
        s.f.act(Deed::Look(Shape::Icons(96)));
        s.f.lay();
        s
    }
    fn asked(s: &Stage) -> Vec<u32> {
        let all = s.f.pictureless(true);
        all.iter()
            .flat_map(|a| a.files.iter().map(|f| f.0))
            .collect()
    }
    fn give(s: &mut Stage, entries: &[u32], image: Option<Arc<Image>>, at_once: bool) {
        let list = s.f.pane().list().unwrap().clone();
        let px = s.f.pane().shape.picture(s.f.scale).unwrap();
        for entry in entries {
            s.f.picture(&(list.clone(), *entry, px), &image, at_once);
        }
    }
    fn there(s: &Stage) -> usize {
        s.f.pane().folder.as_ref().unwrap().pictures.len()
    }

    #[test]
    fn what_is_in_sight_is_asked_for_first_and_then_what_comes_next() {
        let mut s = stage(5000);
        let page = s.f.layout.panes[0].rows.len() as u32;
        assert_eq!(asked(&s), (0..page * 2).collect::<Vec<_>>());
        // What came, and what has none, is not asked for again.
        give(&mut s, &[0, 2], plain(96, 64, [9, 9, 9, 255]), true);
        give(&mut s, &[1], None, true);
        assert_eq!(asked(&s)[..2], [3, 4]);
        // From the end up, the page before it is the next.
        s.key(Key::End, NONE);
        s.key(Key::PageUp, NONE);
        s.key(Key::PageUp, NONE);
        let rows = s.f.layout.panes[0].rows.clone();
        let all = asked(&s);
        assert_eq!(all[0] as usize, rows.start);
        assert!(all.iter().any(|e| (*e as usize) < rows.start));
        assert!(all.iter().all(|e| (*e as usize) < rows.end));
        // Those far away are let go.
        let some = plain(96, 64, [9, 9, 9, 255]);
        give(&mut s, &all, some.clone(), true);
        assert!(there(&s) > all.len());
        let far: Vec<_> = (1000..1000 + page * 3).collect();
        give(&mut s, &far, some, true);
        s.f.lay();
        assert_eq!(there(&s), all.len());
        s.key(Key::Home, NONE);
        s.f.lay();
        assert_eq!(there(&s), 0)
    }
    /// What rushes past is not asked for. What stays is, and all of it as
    /// soon as it stands.
    #[test]
    fn what_only_passes_by_is_not_asked_for() {
        let mut s = stage(5000);
        s.f.pointer = Some((600., 400.));
        let scroll = |s: &mut Stage, turn: f32| {
            for _ in 0..40 {
                s.f.now += 1. / 144.;
                s.f.wheel(turn, 3., NONE);
                s.f.lay()
            }
        };
        scroll(&mut s, 0.9);
        assert!(asked(&s).is_empty());
        assert!(!s.f.pictureless(false).is_empty());
        // Nothing happens, and it is looked at once more.
        let wakes = s.f.wake_at().unwrap();
        assert!(wakes - s.f.now < 0.1);
        s.f.now = wakes;
        s.f.lay();
        let page = s.f.layout.panes[0].rows.len();
        assert_eq!(asked(&s).len(), page * 2);
        assert_eq!(s.f.wake_at(), None);
        // At a pace at which they can be looked at, all are asked for.
        scroll(&mut s, 0.02);
        assert!(asked(&s).len() > page)
    }
    #[test]
    fn only_what_can_have_a_picture_is_asked_for() {
        let mut s = Stage::new();
        let files = [
            ("Folder", 0, 5, 0x10),
            ("away.jpg", 10, 4, 0x40_0000),
            ("notes.txt", 30, 3, 0),
            ("sea.jpg", 20, 2, 0),
        ];
        s.show(r"C:\work", &files);
        assert!(asked(&s).is_empty());
        s.f.act(Deed::Look(Shape::Icons(32)));
        s.f.lay();
        assert!(asked(&s).is_empty());
        s.f.act(Deed::Look(Shape::Icons(48)));
        s.f.lay();
        assert_eq!(asked(&s).len(), 2);
        s.f.shared.borrow_mut().bare.insert("txt".into());
        assert_eq!(asked(&s).len(), 1);
        // The types may have changed.
        s.f.forget_icons();
        assert_eq!(asked(&s).len(), 2)
    }
    #[test]
    fn a_picture_comes_in_once_and_nothing_moves() {
        let mut s = stage(40);
        s.f.motion = true;
        let places = |s: &Stage| -> Vec<Rect> {
            let tiles = s.f.layout.panes[0].tiles.iter();
            tiles.map(|t| t.at).collect()
        };
        let before = places(&s);
        give(&mut s, &[0, 1], plain(96, 64, [9, 9, 9, 255]), false);
        let part =
            |s: &Stage, e: u32| s.f.pane().folder.as_ref().unwrap().pictures[&e].part(s.f.now);
        assert_eq!(part(&s, 0), 0.);
        s.f.now += FADE / 2.;
        assert!(s.f.step(0.06) && (0.4..0.6).contains(&part(&s, 0)));
        s.f.now += FADE;
        assert!(!s.f.step(0.06) && part(&s, 0) == 1.);
        s.f.lay();
        assert!(places(&s) == before);
        // One in another size takes its place at once, and until then the
        // first stands there in the new size.
        s.f.act(Deed::Look(Shape::Icons(128)));
        s.f.lay();
        assert_eq!(asked(&s)[..2], [0, 1]);
        let square = s.f.layout.panes[0].tiles[0].picture;
        let place = |s: &Stage| {
            let f = s.f.pane().folder.as_ref().unwrap();
            f.pictures[&0].place(square, s.f.scale).unwrap()
        };
        let first = place(&s);
        assert_eq!((first.w, first.h.round()), (128., 85.));
        give(&mut s, &[0], plain(128, 85, [9, 9, 9, 255]), false);
        assert_eq!(part(&s, 0), 1.);
        assert_eq!((place(&s).w, place(&s).h), (128., 85.));
        // A file that was written anew keeps the old one until then.
        let names: Vec<String> = (0..40).map(|i| format!("file {i:05}.jpg")).collect();
        let files: Vec<_> = names.iter().map(|n| (n.as_str(), 7, 7, 0)).collect();
        s.f.look_again(std::path::Path::new(r"C:\work"));
        s.answer(&files);
        assert_eq!((asked(&s)[0], place(&s).w), (0, 128.));
        // Without motion one is there at once.
        s.f.motion = false;
        give(&mut s, &[5], plain(96, 64, [9, 9, 9, 255]), false);
        assert_eq!(part(&s, 5), 1.)
    }
    #[test]
    fn a_small_picture_keeps_its_size_and_a_faint_one_gets_a_ground() {
        let of = |image: Option<Arc<Image>>| {
            let mut s = stage(1);
            give(&mut s, &[0], image, true);
            s.f.pane().folder.as_ref().unwrap().pictures[&0].clone()
        };
        let small = of(plain(16, 16, [9, 9, 9, 255]));
        let at = small.place(Rect::new(10., 10., 96., 96.), 1.).unwrap();
        assert_eq!((at.x, at.y, at.w, at.h), (50., 50., 16., 16.));
        assert_eq!(small.ground, Ground::Covered);
        let half = |light: u8| {
            let mut image = plain(16, 16, [light, light, light, 255]).unwrap();
            Arc::get_mut(&mut image).unwrap().pixels[..512].fill(0);
            of(Some(image)).ground
        };
        assert_eq!(half(20), Ground::UnderDark);
        assert_eq!(half(120), Ground::Seen);
        assert_eq!(half(250), Ground::UnderLight)
    }
    #[test]
    fn a_window_nobody_sees_holds_none() {
        let mut s = stage(400);
        let all = asked(&s);
        give(&mut s, &all, plain(96, 64, [9, 9, 9, 255]), true);
        s.f.drop_pictures(true);
        assert_eq!(there(&s), s.f.layout.panes[0].rows.len());
        s.f.drop_pictures(false);
        assert_eq!(there(&s), 0);
        assert_eq!(asked(&s), all)
    }
}
