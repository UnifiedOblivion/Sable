//! Who draws: the processor or the graphics card.
//!
//! The processor needs no driver. A picture costs it some three milliseconds
//! of its time, which is nothing for one that follows a click or a key, and
//! half of a core for one with every refresh. The card needs a third of
//! that, but its driver takes a tenth of a second to come and more memory
//! than everything else here together, and keeps a part of it for good. So
//! the card draws while something moves for longer than a moment, and goes
//! again soon after.
//!
//! It takes over in the middle of the movement. Everything for that is made
//! ready between two pictures, one step at a time, and each step is shorter
//! than a refresh.
use super::*;
use render::chain::{Gone, Next};

/// The card is called once this many pictures have followed each other, for
/// this long.
const MOVES: (u32, f64) = (20, 0.25);
/// Two pictures further apart than this are not one movement.
const APART: f64 = 0.1;
/// The card goes this long after the last of them.
const CALM: f64 = 5.;
/// What was in sight stays for as long, until the compositor has let go.
const GONE: f64 = 0.1;
/// The parts of a window that a new device draws one at a time.
const PARTS: u8 = 3;

/// A device that is to take over, with pages for the windows.
struct Over {
    engine: Engine,
    next: Vec<(HWND, Next)>,
    part: u8,
}
pub struct Turns {
    /// A device that nobody has taken up yet.
    card: Option<Card>,
    over: Option<Over>,
    gone: Option<(f64, Vec<Gone>, Engine)>,
    /// One is being made.
    calling: bool,
    /// The graphics card may be used at all. Most tests do without.
    pub cards: bool,
    /// The movement that goes on or was last: its first picture, its last
    /// one, and how many there were.
    run: (f64, f64, u32),
    /// How long each step to another device took, for the lab.
    #[cfg(test)]
    pub steps: Vec<f64>,
}
impl Default for Turns {
    fn default() -> Self {
        Self {
            card: None,
            over: None,
            gone: None,
            calling: false,
            cards: true,
            run: (f64::MIN, f64::MIN, 0),
            #[cfg(test)]
            steps: vec![],
        }
    }
}
impl Turns {
    /// A picture was drawn, so what was made of this window before is old.
    pub fn drawn(&mut self, hwnd: HWND, at: f64) {
        if at - self.run.1 > APART {
            self.run = (at, at, 0)
        }
        self.run.1 = at;
        self.run.2 += 1;
        let next = self.over.iter_mut().flat_map(|o| &mut o.next);
        next.filter(|n| n.0 == hwnd).for_each(|n| n.1.is_old())
    }
    fn moves(&self) -> bool {
        self.run.2 >= MOVES.0 && self.run.1 - self.run.0 >= MOVES.1
    }
    fn is_calm(&self, at: f64) -> bool {
        at - self.run.1 >= CALM
    }
    /// Something is still to be done until another device draws.
    fn is_open(&self) -> bool {
        self.card.is_some() || self.over.is_some()
    }
    /// When something is to be done here although nothing happens. `still`
    /// is when no picture is due, after which the next step would come.
    pub fn next(&self, warp: bool, still: bool) -> Option<f64> {
        if still && self.is_open() {
            return Some(f64::MIN);
        }
        let gone = self.gone.as_ref().map(|g| g.0 + GONE);
        let calls = !warp && self.cards && !self.calling && !self.is_open();
        let calm = calls.then_some(self.run.1 + CALM);
        gone.into_iter().chain(calm).min_by(f64::total_cmp)
    }
    /// The next look at who should draw finds that nothing moved for long.
    #[cfg(test)]
    pub fn calm_down(&mut self) {
        self.run = (f64::MIN, f64::MIN, 0)
    }
}
impl Manager {
    /// Have the graphics card, or the processor, made ready to take over.
    /// That takes a tenth of a second, so nobody waits for it.
    fn call(&mut self, warp: bool) {
        let t = &mut self.turns;
        if t.calling || t.is_open() || !t.cards {
            return;
        }
        t.calling = true;
        let post = self.post.clone();
        std::thread::spawn(move || post.send(News::Card(Card::new(warp))));
    }
    /// The one that was called is here.
    pub fn came(&mut self, card: Result<Card>) {
        self.turns.calling = false;
        let Some(card) = said(card) else {
            // This PC has none that works. The one that draws goes on.
            self.turns.cards = false;
            return;
        };
        // Something may move again by now, or have stopped.
        if card.warp != self.engine.warp && card.warp == self.turns.is_calm(now()) {
            self.turns.card = Some(card)
        }
    }
    /// See who should draw, after a picture or when the time for it came.
    pub fn take_turns(&mut self) {
        let (at, warp) = (now(), self.engine.warp);
        if warp && self.turns.moves() && !self.turns.is_calm(at) {
            self.call(false)
        } else if !warp && self.turns.is_calm(at) {
            self.call(true)
        }
        if self.turns.gone.take_if(|g| g.0 + GONE <= at).is_some() && warp {
            // What the card's driver had is free only now.
            let _ = release_free_heap();
        }
        // A menu is drawn by the one that opened it. The next goes on after it.
        if self.turns.is_open() && !self.menus.is_open() {
            #[cfg(test)]
            let from = now();
            if said(self.hand_on()).is_none() {
                // A device that cannot do it now will not the next time.
                self.turns.cards = self.engine.lost();
                said(self.start_over());
            }
            #[cfg(test)]
            self.turns.steps.push(now() - from)
        }
    }
    /// The next step on the way to another device.
    fn hand_on(&mut self) -> Result<()> {
        let skin = self.skin;
        let Some(over) = &mut self.turns.over else {
            let Some(card) = self.turns.card.take() else {
                return Ok(());
            };
            self.turns.over = Some(Over {
                engine: Engine::new(&self.renderer, card)?,
                next: vec![],
                part: 0,
            });
            return Ok(());
        };
        let tools = (&*self.renderer, &over.engine);
        over.next
            .retain(|n| self.windows.iter().any(|w| w.hwnd == n.0));
        for w in &self.windows {
            let Some((_, next)) = over.next.iter_mut().find(|n| n.0 == w.hwnd) else {
                over.next.push((w.hwnd, w.screen.next(&over.engine)?));
                return Ok(());
            };
            // One that is not shown yet is drawn when it is.
            if w.waits.is_some() || next.is_whole(&w.screen) {
                continue;
            }
            if over.part < PARTS {
                let part = |c: &render::Canvas| w.files.draw_part(c, &skin, over.part);
                next.rehearse(tools, &w.screen, false, part)?;
                over.part += 1;
                return Ok(());
            }
            // One that moves is drawn at the very end, for it would be
            // another before that.
            if !w.dirty && now() - w.drawn > APART {
                next.rehearse(tools, &w.screen, true, |c| w.files.draw(c, &skin))?;
                return Ok(());
            }
        }
        // What is about to change is drawn first, and this goes on after it.
        if self.windows.iter().any(|w| w.dirty && w.waits.is_none()) {
            return Ok(());
        }
        for w in self.windows.iter().filter(|w| w.waits.is_none()) {
            let next = over.next.iter_mut().find(|n| n.0 == w.hwnd);
            if let Some((_, next)) = next.filter(|n| !n.1.is_whole(&w.screen)) {
                next.rehearse(tools, &w.screen, true, |c| w.files.draw(c, &skin))?
            }
        }
        let Some(over) = self.turns.over.take() else {
            return Ok(());
        };
        let (engine, mut next) = (over.engine, over.next);
        let all = self.windows.iter_mut().filter_map(|w| {
            let i = next.iter().position(|n| n.0 == w.hwnd)?;
            Some((&mut w.screen, next.swap_remove(i).1))
        });
        let gone = Screen::change(all, (&engine, &self.composer))?;
        let old = std::mem::replace(&mut self.engine, engine);
        self.turns.gone = Some((now(), gone, old));
        self.menus.is_old();
        Ok(())
    }
    /// All steps at once, for the tests.
    #[cfg(test)]
    pub fn hand_over(&mut self, card: Card) -> Result<()> {
        self.turns.card = Some(card);
        // One that is to be drawn holds the change up until it is.
        for i in 0..self.windows.len() {
            if self.windows[i].dirty {
                self.draw(i)?
            }
        }
        while self.turns.is_open() {
            self.hand_on()?
        }
        Ok(())
    }
    /// The graphics card is gone: its driver was changed, or the PC slept.
    /// The processor goes on, and the next movement calls the card again.
    pub fn start_over(&mut self) -> Result<()> {
        self.turns = Turns {
            cards: self.turns.cards,
            calling: self.turns.calling,
            ..Default::default()
        };
        self.engine = Engine::new(&self.renderer, Card::new(true)?)?;
        for w in &mut self.windows {
            let (size, scale) = (w.screen.size(), frame::scale(w.hwnd));
            w.screen
                .renew((&self.engine, &self.composer), size, scale)?;
            w.dirty = true
        }
        self.drop_menu();
        Ok(())
    }
}
