//! A look into what was found, in the place of the results: Space shows what
//! is in the chosen file, the arrows go on to the next one, and Space or Esc
//! goes back. It is the view that Files has, for whoever uses Files. For
//! everybody else a space is a space.
use super::*;
use crate::files_window::order_of_dates;
use ::files::{
    preview::{Ask, Clock, Facts, Press, Told, View},
    words, Rect, Skin,
};
use platform_win::listing::{is_far, Moment};
use std::path::{Path, PathBuf};

/// Where it lies in the panel: between the field and the foot.
const HIGH: (f32, f32) = (72., 360.);
const SIDE: f32 = 10.;
/// So far a notch of the wheel turns it.
const WHEEL: f32 = 72.;

/// What of it the pointer can be on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    Body,
    Close,
    In(Press),
}
impl On {
    pub fn is_button(self) -> bool {
        matches!(
            self,
            Self::Close | Self::In(Press::Fetch | Press::Out | Press::Member(_))
        )
    }
}
/// What the pointer can hold on to and pull.
pub const THUMB: Hit = Hit::Look(On::In(Press::Thumb));
pub struct Look {
    view: View,
    /// What was typed when it came. Whoever types on is back at the results.
    typed: String,
    /// Files on other PCs are looked into without being asked.
    network: bool,
    /// How much of it there is, and whether it is on its way out.
    seen: Spring,
    leaves: bool,
}
impl Look {
    fn show(&mut self, path: PathBuf, now: f64) {
        let facts = Facts {
            closed: !self.network && is_far(&path),
            ..Facts::at(path)
        };
        self.view.show(Some(facts), now)
    }
    fn shows(&self) -> Option<&Path> {
        self.view.facts().map(|f| f.path.as_path())
    }
}
impl Launcher {
    /// The file or the folder that Space would show.
    pub fn looks_at(&self) -> Option<&Path> {
        if !self.looks || self.answer.is_some() || self.pinning.is_some() {
            return None;
        }
        let e = self.selected()?;
        if e.file_info.is_some() {
            return Some(Path::new(&*e.target));
        }
        let folder = self.app(e).filter(|a| a.source == "Folder")?;
        Some(Path::new(&folder.target))
    }
    /// A file is shown in the place of the results.
    pub fn is_looked_into(&self) -> bool {
        self.look.as_ref().is_some_and(|l| !l.leaves)
    }
    /// Show what is in the chosen result. False where there is nothing to
    /// look into. One on another PC waits for a button without `network`.
    pub fn look(&mut self, now: f64, network: bool) -> bool {
        let Some(path) = self.looks_at().map(PathBuf::from) else {
            return false;
        };
        let (day_first, whole_day) = order_of_dates();
        let typed = self.query.clone();
        let look = self.look.get_or_insert_with(|| Look {
            view: View::default(),
            typed: String::new(),
            network,
            seen: Spring::default(),
            leaves: false,
        });
        look.view.clock = Clock {
            today: Moment::now(),
            day_first,
            whole_day,
        };
        look.view.aside = 36.;
        look.network = network;
        look.show(path, now);
        (look.typed, look.leaves) = (typed, false);
        true
    }
    /// Go back to the results.
    pub fn look_away(&mut self) {
        if let Some(look) = &mut self.look {
            look.leaves = true
        }
    }
    /// It is gone at once, as Search is.
    pub fn drop_look(&mut self) {
        if let Some(mut look) = self.look.take() {
            look.view.show(None, 0.);
            self.keep_wants(&mut look.view)
        }
    }
    fn keep_wants(&mut self, view: &mut View) {
        let (asks, stops) = view.wants();
        self.look_wants.0.extend(asks);
        self.look_wants.1.extend(stops)
    }
    /// What is to be found out for it, and the tickets nobody waits for.
    pub fn look_wants(&mut self) -> (Vec<Ask>, Vec<u64>) {
        std::mem::take(&mut self.look_wants)
    }
    /// Whether an answer is for it.
    pub fn look_awaits(&self, ticket: u64) -> bool {
        self.look.as_ref().is_some_and(|l| l.view.awaits(ticket))
    }
    pub fn look_told(&mut self, ticket: u64, told: Told, now: f64) {
        if let Some(look) = &mut self.look {
            look.view.told(ticket, told, now);
        }
    }
    /// When it looks different although nothing happens.
    pub fn look_wakes(&self) -> Option<f64> {
        self.look.as_ref()?.view.wake_at()
    }
    fn look_room(&self) -> Rect {
        Rect::new(SIDE, HIGH.0, self.width() - 2. * SIDE, HIGH.1)
    }
    fn look_close(&self) -> Rect {
        let at = self.look_room();
        Rect::new(at.right() - 38., at.y + 8., 30., 28.)
    }
    /// Its next frame: it follows the choice, and lies in its place. True
    /// while it moves.
    pub fn step_look(&mut self, dt: f32, now: f64, r: &Renderer, scale: f32, reduce: bool) -> bool {
        let Some(mut look) = self.look.take() else {
            return false;
        };
        let chosen = self.looks_at().filter(|_| look.typed == self.query);
        look.leaves |= chosen.is_none();
        if !look.leaves {
            if let Some(path) = chosen.filter(|p| look.shows() != Some(p)) {
                look.show(path.into(), now)
            }
            look.view.lay(self.look_room(), scale, r, now)
        }
        let speed = self.prefs.animation_speed.factor();
        let instant = reduce || !self.prefs.fades;
        let fades = look.seen.fade(!look.leaves, 0.12, 0.1, dt * speed, instant);
        let moves = look.view.step(dt.into(), now);
        let gone = look.leaves && !fades;
        if gone {
            look.view.show(None, now)
        }
        self.keep_wants(&mut look.view);
        self.look = (!gone).then_some(look);
        fades || moves && !gone
    }
    pub(super) fn look_hit(&self, x: f32, y: f32) -> Option<Hit> {
        let look = self.look.as_ref()?;
        if self.look_close().has((x, y)) {
            return Some(Hit::Look(On::Close));
        }
        let presses = look.view.presses();
        if let Some(press) = presses.iter().find(|p| p.1.has((x, y))) {
            return Some(Hit::Look(On::In(press.0)));
        }
        let there = self.look_room().has((x, y));
        there.then_some(Hit::Look(On::Body))
    }
    /// A press on it came up where it went down.
    pub fn look_press(&mut self, on: On) {
        match on {
            On::Close => self.look_away(),
            On::In(press) => {
                if let Some(look) = &mut self.look {
                    look.view.press(press)
                }
            }
            On::Body => {}
        }
    }
    /// The thumb of its bar goes with the pointer. `down` as the button went
    /// down on it.
    pub fn look_pull(&mut self, y: f32, down: bool) {
        let Some(look) = &mut self.look else { return };
        if down {
            self.grip = y - look.view.thumb().map_or(y, |t| t.y)
        } else {
            look.view.thumb_to(y - self.grip)
        }
    }
    /// All of it is there, and nothing of it moves.
    #[cfg(test)]
    pub fn look_stands(&self) -> bool {
        let look = self.look.as_ref();
        look.is_some_and(|l| l.seen.x >= 1. && l.view.is_whole())
    }
    #[cfg(test)]
    pub fn look_thumb(&self) -> Option<f32> {
        Some(self.look.as_ref()?.view.thumb()?.y)
    }
    /// Turn it with the wheel. It glides by whole notches.
    pub fn look_turn(&mut self, notches: f32, glides: bool) {
        if let Some(look) = &mut self.look {
            let whole = glides && notches.fract() == 0.;
            look.view.turn(f64::from(-notches * WHEEL), whole)
        }
    }
    pub fn look_page(&mut self, down: bool, glides: bool) {
        if let Some(look) = &mut self.look {
            look.view.page(down, glides)
        }
    }
    pub fn look_end(&mut self, last: bool) {
        if let Some(look) = &mut self.look {
            look.view.end(last)
        }
    }
    /// All that is said of the file, and the words of it that are in sight.
    pub fn look_spoken(&self) -> Option<(String, Option<String>)> {
        let look = self.look.as_ref().filter(|l| !l.leaves)?;
        Some((look.view.spoken(), look.view.reads()))
    }
    /// The results, or what is in one of them.
    pub(super) fn draw_results(&self, c: &Canvas, p: Palette) {
        let Some(look) = &self.look else {
            return self.body(c, p);
        };
        let seen = look.seen.x;
        c.fade(1. - seen, || self.body(c, p));
        c.fade(seen, || {
            c.fill(20., FIELD, self.width() - 40., c.px, 0., WHITE, 0.085);
            let at = self.look_room();
            self.well(c, p, at.x, at.w);
            let over = match self.hover.target {
                Some(Hit::Look(On::In(press))) => Some(press),
                _ => None,
            };
            let skin = Skin::on(p, self.hue);
            look.view.draw(c, &skin, (0., 0.), over);
            let close = self.look_close();
            let hot = self.hover.amount(Hit::Look(On::Close));
            c.wash(close.x, close.y, close.w, close.h, 8., hot);
            let ink = if hot > 0.5 { WHITE } else { p.secondary_ink() };
            let (x, y) = (close.x + (close.w - 14.) / 2., close.mid() - 7.);
            c.glyph(Glyph::Close, x, y, 14., ink)
        })
    }
    /// What a screen reader calls a part of it, and the keys that do the same.
    pub(super) fn look_words(&self, on: On) -> (String, &'static str) {
        match on {
            On::Body => (words::PREVIEW.into(), ""),
            On::Close => (words::CLOSE_PREVIEW.into(), "Space"),
            On::In(press) => {
                let look = self.look.as_ref();
                (look.map_or_else(String::new, |l| l.view.name_of(press)), "")
            }
        }
    }
}

/// Whoever does not want files on other PCs looked into has to say so for each
/// of them. Its name alone tells that it is there, and nobody asks for it.
#[test]
fn a_file_on_another_pc_waits_for_a_button() {
    let (r, _) = render::headless(8, 8).unwrap();
    for (path, network, closed) in [
        (r"\\server\share\zzzqqq.txt", false, true),
        (r"\\server\share\zzzqqq.txt", true, false),
        (r"C:\one\zzzqqq.txt", false, false),
    ] {
        let mut bar = Launcher::new(true);
        bar.set("zzzqqq");
        let s = &mut bar.search;
        let info = ::search::FileInfo {
            bytes: 8,
            modified_ms: None,
        };
        s.add_file_with_info(s.generation, "zzzqqq.txt", path, "", Some(info));
        let is = |h: &::search::Hit| s.entry(h.id).unwrap().file_info.is_some();
        let file = s.hits.iter().position(is);
        bar.select(file.unwrap());
        bar.looks = true;
        assert!(bar.look(0., network));
        bar.step_look(0.1, 0.1, &r, 1., true);
        assert_eq!(bar.look_wants().0.is_empty(), closed, "{path}");
        let button = bar.look_words(On::In(Press::Fetch)).0;
        assert_eq!(button, if closed { words::LOOK_IN } else { "" });
        if closed {
            bar.look_press(On::In(Press::Fetch));
            bar.step_look(0.1, 0.3, &r, 1., true);
            assert_eq!(bar.look_wants().0.len(), 1)
        }
    }
}
