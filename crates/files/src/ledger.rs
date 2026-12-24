//! The sheet about a job that changes files. Before anything is changed it
//! lists all that the job has to ask, and afterwards what was not done and
//! why. Both are rows to go through, each with what can be done about it, and
//! buttons below for all of them.
use crate::{
    layout::{thumb, Layout, INSET, TEXT},
    pane::glided,
    sheet::Sheet,
    shown::Picture,
    words, Deed, Files, Iconless, Key, Mods, Part, Rect, Spot, Step, Want,
};
use platform_win::listing::{Listing, AWAY, FOLDER};
use render::Image;
use std::{collections::HashMap, ops::Range, path::PathBuf, rc::Rc, sync::Arc};

/// What can be answered. What each means for a question stands on its button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pick {
    Both,
    Replace,
    Skip,
    /// Do it, though it cannot be taken back.
    Yes,
    Again,
}
impl Pick {
    const ALL: [Self; 5] = [
        Self::Both,
        Self::Replace,
        Self::Skip,
        Self::Yes,
        Self::Again,
    ];
    /// Something goes with it that somebody may miss.
    pub fn is_bold(self) -> bool {
        matches!(self, Self::Replace | Self::Yes)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Pick(Pick),
    Step(Step),
}
/// The buttons of a row. Rows of one kind share them.
pub type Acts = Rc<[(Act, String)]>;
/// One question, or one file that was not done.
#[derive(Clone, Debug)]
pub struct Row {
    /// To answer with.
    pub id: u32,
    pub name: String,
    /// What is asked about it or was said of it, and where it is.
    pub more: String,
    pub acts: Acts,
    /// The file that comes and the one that is there, by their places in the
    /// list of the sheet.
    pub two: Option<[u32; 2]>,
}
/// What a sheet is to say.
#[derive(Clone, Debug, Default)]
pub struct Sayings {
    pub number: u128,
    pub title: String,
    pub rows: Vec<Row>,
    /// The files that are compared, and where each lies.
    pub list: Arc<Listing>,
    pub paths: Vec<PathBuf>,
    /// It asks something, and otherwise it tells.
    pub asks: bool,
    /// The rest of the job is done. What it asks now can wait.
    pub begun: bool,
    /// What can be done about all that it tells.
    pub steps: Vec<(Step, String)>,
}
/// What can be pressed on the sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// Nothing, but it is not for what lies below either.
    Sheet,
    Row(usize),
    /// A button of a row.
    Act(usize, usize),
    /// A button at the foot.
    Foot(usize),
    Thumb,
    Track(bool),
}
/// What a button at the foot does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    /// Answer every row that can be answered so.
    All(Pick),
    /// Leave out the files that are the same already.
    Same,
    /// Answer the one question there is.
    One(Pick),
    Step(Step),
    /// End the job, or put the sheet away.
    Leave,
    /// Send the answers.
    Go,
}
pub struct Ledger {
    pub(crate) sheet: Sheet,
    pub say: Sayings,
    picked: Vec<Option<Pick>>,
    /// The row the keyboard is on.
    pub at: usize,
    /// The list, or one of the buttons at the foot, counted from one.
    pub stop: usize,
    pub(crate) top: f64,
    glide: Option<f64>,
    /// Rows whose two files have the same size and the same day.
    same: Vec<usize>,
    /// What can be answered for all.
    all: Vec<(Pick, String)>,
    pictures: HashMap<u32, Picture>,
}
#[derive(Clone, Debug, Default)]
pub struct Button {
    pub press: Option<Press>,
    pub at: Rect,
    pub name: String,
}
/// Where the parts of the sheet are once it is open.
#[derive(Clone, Debug, Default)]
pub struct Places {
    pub at: Rect,
    pub open: bool,
    pub title: Rect,
    pub list: Rect,
    pub rows: Range<usize>,
    pub thumb: Option<Rect>,
    /// The two files stand beside the name, and else below it.
    pub wide: bool,
    /// How much of the width the buttons of a row take.
    pub acts: f32,
    /// Before the buttons for all rows, where there are some.
    pub all: Option<Rect>,
    pub buttons: Vec<Button>,
}
impl Places {
    /// The same while the sheet is somewhere else on its way.
    pub(crate) fn moved(&self, (dx, dy): (f32, f32)) -> Self {
        let by = |r: Rect| Rect::new(r.x + dx, r.y + dy, r.w, r.h);
        let mut all = self.clone();
        all.at = by(all.at);
        all.title = by(all.title);
        all.list = by(all.list);
        all.thumb = all.thumb.map(by);
        all.all = all.all.map(by);
        all.buttons.iter_mut().for_each(|b| b.at = by(b.at));
        all
    }
}
const HEAD: f32 = 44.;
/// The same where there is hardly any room.
const LOW: f32 = 34.;
const FOOT: f32 = 46.;
const BUTTON: f32 = 30.;
const SMALL: f32 = 26.;
const BETWEEN: f32 = 8.;
/// How high a row is: one that tells, one with two files beside the name, and
/// one with them below it.
const TELLS: f32 = 46.;
const BESIDE: f32 = 56.;
const BELOW: f32 = 96.;
/// The edge of the square a picture has.
pub(crate) const PICTURE: f32 = 40.;
/// Two times closer than this are the same: some drives count in two seconds.
const MOMENT: i64 = 2 * 10_000_000;

impl Ledger {
    fn new(sheet: Sheet, say: Sayings) -> Self {
        let same = (0..say.rows.len()).filter(|i| is_same(&say, *i));
        let same: Vec<usize> = same.collect();
        let named = |pick: Pick| {
            let mut acts = say.rows.iter().flat_map(|r| r.acts.iter());
            let act = acts.find(|a| a.0 == Act::Pick(pick))?;
            Some((pick, act.1.clone()))
        };
        let all = Pick::ALL.into_iter().filter_map(named).collect();
        let mut ledger = Self {
            sheet,
            picked: vec![None; say.rows.len()],
            at: 0,
            stop: 0,
            top: 0.,
            glide: None,
            same,
            all,
            pictures: HashMap::new(),
            say,
        };
        // One question is answered by its button. The keyboard is on the
        // first that destroys nothing.
        let quiet = |d: &Does| !matches!(d, Does::One(p) if p.is_bold());
        let foot = ledger.foot();
        if ledger.is_one() || !ledger.say.asks {
            let at = foot.iter().position(|f| quiet(&f.0)).unwrap_or(0);
            ledger.stop = at + 1
        }
        ledger
    }
    /// It has one question and nothing else, so its buttons are the answers.
    pub fn is_one(&self) -> bool {
        self.say.asks && self.say.rows.len() == 1
    }
    pub fn picked(&self, row: usize) -> Option<Pick> {
        self.picked.get(row).copied().flatten()
    }
    pub fn undecided(&self) -> usize {
        self.picked.iter().filter(|p| p.is_none()).count()
    }
    fn may(&self, row: usize, pick: Pick) -> bool {
        let mut acts = self.say.rows[row].acts.iter();
        acts.any(|a| a.0 == Act::Pick(pick))
    }
    /// The buttons at the foot, from left to right.
    pub fn foot(&self) -> Vec<(Does, String)> {
        let mut out = vec![];
        if self.is_one() {
            out.extend(
                self.all
                    .iter()
                    .map(|(p, name)| (Does::One(*p), name.clone())),
            )
        } else if self.say.asks {
            out.extend(
                self.all
                    .iter()
                    .map(|(p, name)| (Does::All(*p), name.clone())),
            );
            if !self.same.is_empty() {
                out.push((Does::Same, words::skip_same(self.same.len())))
            }
        } else {
            let steps = self.say.steps.iter();
            out.extend(steps.map(|(s, name)| (Does::Step(*s), name.clone())))
        }
        let leave = match (self.say.asks, self.say.begun) {
            (true, true) => words::LATER,
            (true, false) => words::CANCEL,
            _ => words::CLOSE,
        };
        out.push((Does::Leave, leave.into()));
        if self.say.asks && !self.is_one() {
            out.push((Does::Go, words::go_on(self.undecided())))
        }
        out
    }
    fn row_high(&self, wide: bool) -> f32 {
        match (self.say.rows.iter().any(|r| r.two.is_some()), wide) {
            (false, _) => TELLS,
            (_, true) => BESIDE,
            _ => BELOW,
        }
    }
    fn most(&self, l: &Places) -> f64 {
        let all = self.say.rows.len() as f64 * f64::from(self.row_high(l.wide));
        (all - f64::from(l.list.h)).max(0.)
    }
    /// The whole of a row, also what is out of sight.
    pub fn whole(&self, l: &Places, i: usize) -> Rect {
        let high = self.row_high(l.wide);
        let y = l.list.y + (i as f64 * f64::from(high) - self.top) as f32;
        Rect::new(l.list.x, y, l.list.w, high)
    }
    /// What is in sight of it.
    pub fn place(&self, l: &Places, i: usize) -> Rect {
        let r = self.whole(l, i);
        let (top, foot) = (r.y.max(l.list.y), r.foot().min(l.list.foot()));
        Rect::new(r.x, top, r.w, (foot - top).max(0.))
    }
    /// The two files of a row that is seen as `row`.
    pub(crate) fn sides(&self, l: &Places, row: Rect) -> [Rect; 2] {
        let x = row.x + INSET;
        let inner = row.w - 2. * INSET;
        if l.wide {
            let room = inner - l.acts;
            let wide = (room * 0.31).clamp(150., 230.);
            let at = |k: f32| Rect::new(x + room - k * wide, row.y, wide - BETWEEN, row.h);
            [at(2.), at(1.)]
        } else {
            let wide = inner / 2.;
            let at = |k: f32| Rect::new(x + k * wide, row.y + 44., wide - BETWEEN, row.h - 52.);
            [at(0.), at(1.)]
        }
    }
    /// The name of a row, with what is said below it.
    pub(crate) fn name(&self, l: &Places, i: usize, row: Rect) -> Rect {
        let x = row.x + INSET;
        let inner = row.w - 2. * INSET;
        let two = self.say.rows[i].two.is_some();
        let w = if two && l.wide {
            self.sides(l, row)[0].x - x - 2. * BETWEEN
        } else if l.acts > 0. {
            inner - l.acts - BETWEEN
        } else {
            inner
        };
        let h = if two && !l.wide { 44. } else { row.h };
        Rect::new(x, row.y, w.max(40.), h)
    }
    /// The size of a picture of this sheet, in pixels.
    fn px(scale: f32) -> u32 {
        (PICTURE * scale).round() as u32
    }
    pub(crate) fn picture(&self, entry: u32) -> Option<&Picture> {
        self.pictures.get(&entry).filter(|p| p.image.is_some())
    }
    /// Which of the two is the newer one, and which the larger.
    pub fn marks(&self, row: usize) -> [(bool, bool); 2] {
        let Some([a, b]) = self.say.rows[row].two else {
            return Default::default();
        };
        let l = &self.say.list;
        let (a, b) = (a as usize, b as usize);
        if l.is(a, FOLDER) || l.is(b, FOLDER) {
            return Default::default();
        }
        let newer = l.time(a) - l.time(b);
        let (old, new) = (newer < -MOMENT, newer > MOMENT);
        [(new, l.size(a) > l.size(b)), (old, l.size(b) > l.size(a))]
    }
}
fn leads_away(deed: Deed) -> bool {
    use Deed::*;
    matches!(
        deed,
        Back | Forward
            | Up
            | Go(_)
            | NewTab
            | CloseTab
            | ReopenTab
            | NextTab
            | PreviousTab
            | NewWindow
            | EditPath
            | Commands
            | Side
            | OtherPane
            | FullScreen
            | NextPart
            | PreviousPart
    )
}
fn is_same(say: &Sayings, row: usize) -> bool {
    let r = &say.rows[row];
    let skips = r.acts.iter().any(|a| a.0 == Act::Pick(Pick::Skip));
    let Some([a, b]) = r.two.filter(|_| skips) else {
        return false;
    };
    let (l, a, b) = (&say.list, a as usize, b as usize);
    let files = !l.is(a, FOLDER) && !l.is(b, FOLDER);
    let day = l.time(a) != 0 && (l.time(a) - l.time(b)).abs() <= MOMENT;
    files && day && l.size(a) == l.size(b)
}
impl Files {
    /// The sheet about a job, unless it is on its way back.
    pub fn ledger(&self) -> Option<&Ledger> {
        self.ledger.as_ref().filter(|b| !b.sheet.is_leaving())
    }
    fn ledger_mut(&mut self) -> Option<&mut Ledger> {
        self.ledger.as_mut().filter(|b| !b.sheet.is_leaving())
    }
    /// Somebody writes here, so nothing may come up under their fingers.
    pub fn is_written_in(&self) -> bool {
        self.well().is_some() || self.batch().is_some() || self.is_held()
    }
    /// Ask or tell something about a job, on a sheet over the files.
    pub fn say(&mut self, say: Sayings) {
        self.leave_wells();
        self.close_peek();
        self.part = Part::List;
        let old = self.ledger.take().filter(|l| {
            !l.sheet.is_leaving() && (l.say.number, l.say.asks) == (say.number, say.asks)
        });
        let mut new = Ledger::new(self.sheet(), say);
        if let Some(old) = old {
            // One that has something new to say stays where it is, with what
            // was answered already.
            new.sheet.is_there();
            let ids = old.say.rows.iter().map(|r| r.id);
            let picks: HashMap<u32, Pick> = ids
                .zip(&old.picked)
                .filter_map(|(id, p)| Some((id, (*p)?)))
                .collect();
            for row in 0..new.picked.len() {
                let pick = picks.get(&new.say.rows[row].id).copied();
                new.picked[row] = pick.filter(|p| new.may(row, *p))
            }
            let on = old.say.rows.get(old.at).map(|r| r.id);
            let at = new.say.rows.iter().position(|r| Some(r.id) == on);
            (new.at, new.top) = (at.unwrap_or(0), old.top);
            if new.foot().len() == old.foot().len() {
                new.stop = old.stop
            }
            if Arc::ptr_eq(&new.say.list, &old.say.list) {
                new.pictures = old.pictures
            }
        }
        self.ledger = Some(new)
    }
    /// A job asks nothing any more. False where its questions were not shown.
    pub fn unsay_asked(&mut self, number: u128) -> bool {
        let asks = |l: &Ledger| l.say.asks && l.say.number == number;
        let shown = self.ledger().is_some_and(asks);
        if shown {
            self.unsay(None)
        }
        shown
    }
    /// Put it away, whatever it is about or only when it is about one job.
    pub fn unsay(&mut self, number: Option<u128>) {
        let (now, motion, to) = (self.now, self.motion, self.place_of_choice());
        let stays = self.ledger_mut().is_none_or(|b| {
            number.is_some_and(|n| n != b.say.number) || b.sheet.leave(to, now, motion)
        });
        if !stays {
            self.ledger = None
        }
    }
    fn do_foot(&mut self, i: usize) {
        let Some(b) = self.ledger_mut() else { return };
        let number = b.say.number;
        let Some((does, _)) = b.foot().get(i).cloned() else {
            return;
        };
        match does {
            Does::All(pick) => {
                for row in 0..b.picked.len() {
                    if b.may(row, pick) {
                        b.picked[row] = Some(pick)
                    }
                }
                if b.undecided() == 0 {
                    // The next Enter sends them.
                    b.stop = b.foot().len()
                }
            }
            Does::Same => {
                for row in b.same.clone() {
                    b.picked[row] = Some(Pick::Skip)
                }
            }
            Does::One(pick) => {
                b.picked[0] = Some(pick);
                self.send_answers()
            }
            Does::Step(step) => self.want(Want::Step(number, step)),
            Does::Leave => self.leave_ledger(),
            Does::Go if b.undecided() == 0 => self.send_answers(),
            Does::Go => self.go_undecided(),
        }
    }
    fn send_answers(&mut self) {
        let Some(b) = self.ledger_mut() else { return };
        let rows = b.say.rows.iter().zip(&b.picked);
        let answers = rows.filter_map(|(r, p)| Some((r.id, (*p)?))).collect();
        let number = b.say.number;
        self.want(Want::Answer(number, answers));
        self.unsay(None)
    }
    /// Escape, and the button for it. A job that has changed nothing is ended
    /// with that. One that has done all else keeps its questions for later.
    fn leave_ledger(&mut self) {
        let Some(b) = self.ledger() else { return };
        let (number, asks, begun) = (b.say.number, b.say.asks, b.say.begun);
        match (asks, begun) {
            (true, false) => self.want(Want::Step(number, Step::Cancel)),
            (true, true) => {}
            _ => self.want(Want::Step(number, Step::Close)),
        }
        self.unsay(None)
    }
    /// On to the next row that has no answer, from this one on and round the
    /// end.
    fn go_undecided(&mut self) {
        let Some(b) = self.ledger_mut() else { return };
        let n = b.picked.len();
        let next = (0..n).map(|i| (b.at + i) % n);
        let next = next.into_iter().find(|i| b.picked[*i].is_none());
        if let Some(next) = next {
            (b.at, b.stop) = (next, 0);
            self.show_row(next)
        }
    }
    fn pick(&mut self, row: usize, k: usize, on: bool) {
        let Some(b) = self.ledger_mut() else { return };
        let act = b.say.rows.get(row).and_then(|r| r.acts.get(k));
        let Some((act, _)) = act.cloned() else { return };
        b.at = row;
        match act {
            Act::Step(step) => {
                let (number, id) = (b.say.number, b.say.rows[row].id);
                self.want(Want::About(number, id, step))
            }
            Act::Pick(pick) => {
                b.picked[row] = Some(pick);
                if on && b.undecided() > 0 {
                    return self.go_undecided();
                }
                if on {
                    b.stop = b.foot().len()
                }
            }
        }
    }
    fn show_row(&mut self, i: usize) {
        let Some(l) = self.layout.ledger.clone() else {
            return;
        };
        if let Some(b) = self.ledger_mut() {
            let high = f64::from(b.row_high(l.wide));
            let top = i as f64 * high;
            let least = top + high - f64::from(l.list.h);
            b.top = b.top.min(top).max(least).clamp(0., b.most(&l));
            b.glide = None
        }
    }
    /// A key while the sheet is open. False where it means something else.
    pub(crate) fn ledger_key(&mut self, key: Key, m: Mods, again: bool) -> bool {
        let Some(b) = self.ledger_mut() else {
            return false;
        };
        let (n, stops) = (b.say.rows.len(), b.foot().len() + 1);
        let plain = m == Mods::default();
        let on_list = b.stop == 0;
        let page = match &self.layout.ledger {
            Some(l) => (l.list.h / self.ledger().map_or(1., |b| b.row_high(l.wide))) as usize,
            None => 1,
        };
        let Some(b) = self.ledger_mut() else {
            return false;
        };
        let to = |b: &mut Ledger, at: usize| {
            (b.at, b.stop) = (at.min(n.saturating_sub(1)), 0);
            Some(b.at)
        };
        let mut seen = None;
        match key {
            Key::Escape => self.leave_ledger(),
            // A figure answers this row, and with Ctrl every row.
            Key::Letter(c @ '1'..='9') if !m.alt && !m.shift => {
                let k = c as usize - '1' as usize;
                if m.ctrl || b.is_one() {
                    if k < b.all.len() && b.say.asks && !again {
                        self.do_foot(k)
                    }
                } else if !again {
                    let row = b.at;
                    self.pick(row, k, true)
                }
            }
            Key::Tab if !m.ctrl && !m.alt => {
                let by = if m.shift { stops - 1 } else { 1 };
                b.stop = (b.stop + by) % stops
            }
            Key::Enter | Key::Space if again || !plain => {}
            Key::Enter | Key::Space if !on_list => {
                let i = b.stop - 1;
                self.do_foot(i)
            }
            Key::Enter if b.say.asks && b.undecided() == 0 => self.send_answers(),
            Key::Enter if b.say.asks => self.go_undecided(),
            Key::Enter | Key::Space if !b.say.asks => {
                let at = b.at;
                self.pick(at, 0, false)
            }
            Key::Up if plain => seen = to(b, b.at.saturating_sub(1)),
            Key::Down if plain => {
                let next = if on_list { b.at + 1 } else { b.at };
                seen = to(b, next)
            }
            Key::PageUp if plain => seen = to(b, b.at.saturating_sub(page.max(1))),
            Key::PageDown if plain => seen = to(b, b.at + page.max(1)),
            Key::Home if plain => seen = to(b, 0),
            Key::End if plain => seen = to(b, n),
            Key::Left | Key::Right if plain && !on_list => {
                let last = stops - 1;
                let next = if key == Key::Left {
                    b.stop.saturating_sub(1).max(1)
                } else {
                    (b.stop + 1).min(last)
                };
                b.stop = next
            }
            // Through the answers of a row, as through the parts of a switch.
            Key::Left | Key::Right if plain && b.say.asks => {
                let (row, acts) = (b.at, b.say.rows[b.at].acts.clone());
                let now = acts
                    .iter()
                    .position(|a| b.picked[row].is_some_and(|p| a.0 == Act::Pick(p)));
                let next = match (now, key) {
                    (None, Key::Right) => 0,
                    (None, _) => acts.len() - 1,
                    (Some(i), Key::Right) => (i + 1).min(acts.len() - 1),
                    (Some(i), _) => i.saturating_sub(1),
                };
                self.pick(row, next, false)
            }
            // To another folder, tab or part of the window. Nothing is done
            // with the files below while this is open.
            _ => return !Deed::of(key, m).is_some_and(leads_away),
        }
        if let Some(row) = seen {
            self.show_row(row)
        }
        true
    }
    fn turn_ledger(&mut self, by: f64, whole: bool) {
        let Some(l) = self.layout.ledger.clone() else {
            return;
        };
        let Some(b) = self.ledger_mut() else { return };
        let to = (b.glide.unwrap_or(b.top) + by).clamp(0., b.most(&l));
        b.glide = whole.then_some(to);
        if !whole {
            b.top = to
        }
    }
    /// A turn of the wheel over the sheet. True where that was so.
    pub(crate) fn wheel_ledger(&mut self, by: f64, whole: bool) -> bool {
        let at = self.layout.ledger.as_ref().map(|l| l.at);
        let over = self.pointer.is_some_and(|p| at.is_some_and(|at| at.has(p)));
        if over {
            self.turn_ledger(by, whole)
        }
        over
    }
    pub(crate) fn step_ledger(&mut self, dt: f64) -> bool {
        let (now, px) = (self.now, 1. / f64::from(self.scale));
        let Some(b) = &mut self.ledger else {
            return false;
        };
        if b.glide.is_some_and(|to| glided(&mut b.top, to, dt, px)) {
            b.glide = None
        }
        let fades = b.pictures.values().any(|p| p.part(now) < 1.);
        b.glide.is_some() || b.sheet.moves(now) || b.sheet.is_leaving() || fades
    }
    pub(crate) fn ledger_thumb_to(&mut self, y: f32) {
        let Some(l) = self.layout.ledger.clone() else {
            return;
        };
        if let Some(b) = self.ledger_mut() {
            let way = (l.list.h - 8. - l.thumb.map_or(0., |t| t.h)).max(1.);
            let part = ((y - l.list.y - 4.) / way).clamp(0., 1.);
            b.top = (f64::from(part) * b.most(&l)).round();
            b.glide = None
        }
    }
    pub(crate) fn press_ledger(&mut self, what: Press) {
        let page = self.layout.ledger.as_ref().map_or(0., |l| l.list.h * 0.9);
        let whole = self.motion;
        let Some(b) = self.ledger_mut() else { return };
        match what {
            Press::Row(i) => (b.at, b.stop) = (i, 0),
            Press::Act(row, k) => {
                b.stop = 0;
                self.pick(row, k, false)
            }
            Press::Foot(i) => self.do_foot(i),
            Press::Track(down) => {
                let by = f64::from(page) * if down { 1. } else { -1. };
                self.turn_ledger(by, whole)
            }
            Press::Sheet | Press::Thumb => {}
        }
    }
    /// Bring the keyboard to a part of the sheet.
    pub(crate) fn reach_ledger(&mut self, what: Press) {
        let Some(b) = self.ledger_mut() else { return };
        match what {
            Press::Row(i) | Press::Act(i, _) => {
                (b.at, b.stop) = (i, 0);
                self.show_row(i)
            }
            Press::Foot(i) => b.stop = i + 1,
            _ => {}
        }
    }
    /// What on the sheet the keyboard is on.
    pub fn ledger_stop(&self) -> Option<Press> {
        let b = self.ledger()?;
        Some(match b.stop {
            0 => Press::Row(b.at),
            i => Press::Foot(i - 1),
        })
    }

    pub(crate) fn lay_ledger(&mut self, l: &mut Layout) {
        if self.ledger.as_ref().is_some_and(|b| self.is_over(&b.sheet)) {
            self.ledger = None
        }
        let Some(mut b) = self.ledger.take() else {
            return;
        };
        let pane = &l.panes[self.at_pane().min(l.panes.len() - 1)];
        let mut list = pane.list;
        // From the names of the columns to the foot of the window.
        let all = Rect::new(list.x, pane.sheet.y, list.w, l.foot.foot() - pane.sheet.y);
        let p = self.places_of(&mut b, list, all);
        if p.at.y < list.y {
            list = all
        }
        if p.open {
            let mut press = |what: Press, at: Rect, name: &str| {
                l.add(Spot::Ledger(what), at, name);
            };
            // Nor is what lies beside it to be reached before it is done with.
            press(Press::Sheet, list, "");
            for i in p.rows.clone() {
                press(Press::Row(i), b.place(&p, i), &b.say.rows[i].name)
            }
            for button in &p.buttons {
                if let Some(what) = button.press {
                    press(what, button.at, &button.name)
                }
            }
            if let Some(t) = p.thumb {
                let bar = |y: f32, foot: f32| Rect::new(t.x - 4., y, 14., (foot - y).max(0.));
                press(Press::Track(false), bar(p.list.y, t.y), "");
                press(Press::Track(true), bar(t.foot(), p.list.foot()), "");
                press(Press::Thumb, bar(t.y, t.foot()), "")
            }
        }
        l.ledger = Some(p);
        self.ledger = Some(b)
    }
    /// It lies over the list, or over `all` where that has no room for one
    /// question.
    fn places_of(&self, b: &mut Ledger, list: Rect, all: Rect) -> Places {
        let r = &self.renderer;
        let mut at = b.sheet.lay(list);
        let wide_of = |name: &str| r.line_width(name, TEXT, 1).ceil();
        let inner = Rect::new(at.x + INSET + 4., at.y, at.w - 2. * INSET - 8., at.h);
        let mut p = Places {
            open: !b.sheet.is_leaving(),
            wide: inner.w >= 760.,
            ..Default::default()
        };
        // The buttons at the foot: what is for all at the left, what ends it
        // at the right, and in two lines where one is too short for both.
        let foot = b.foot();
        let ends = |d: &Does| matches!(d, Does::Leave | Does::Go);
        let size = |name: &str| wide_of(name) + 24.;
        let room = |end: bool| -> f32 {
            let some = foot.iter().filter(|f| ends(&f.0) == end);
            some.map(|f| size(&f.1) + BETWEEN).sum()
        };
        let many = b.say.asks && !b.is_one();
        let label = r.line_width(words::FOR_ALL, TEXT, 0).ceil() + 2.;
        let before = if many { label + BETWEEN } else { 0. };
        let two = before + room(false) + room(true) > inner.w;
        let high = if two { FOOT + BUTTON + BETWEEN } else { FOOT };
        let mut head = HEAD;
        if at.h < head + b.row_high(p.wide) + high {
            (at, head) = (b.sheet.lay(all), LOW)
        }
        // A few rows leave the folder below them in sight.
        let rows = b.say.rows.len() as f32 * b.row_high(p.wide);
        let at = b.sheet.no_higher((head + rows + 2. + high).min(at.h));
        p.at = at;
        p.title = Rect::new(inner.x, at.y, inner.w, head);
        let y = at.foot() - high + 8.;
        let last = at.foot() - FOOT + 8.;
        if many {
            p.all = Some(Rect::new(inner.x, y, label, BUTTON))
        }
        let mut left = inner.x + before;
        let mut right = inner.right();
        let mut found = vec![];
        for (i, (does, name)) in foot.iter().enumerate().rev() {
            if ends(does) {
                let w = size(name);
                right -= w;
                found.push((i, Rect::new(right, last, w, BUTTON), name.clone()));
                right -= BETWEEN
            }
        }
        for (i, (does, name)) in foot.iter().enumerate() {
            if !ends(does) {
                let w = size(name).min((inner.right() - left).max(0.));
                found.push((i, Rect::new(left, y, w, BUTTON), name.clone()));
                left += w + BETWEEN
            }
        }
        found.sort_by_key(|f| f.0);
        p.list = Rect::new(at.x, at.y + head, at.w, (at.h - head - high).max(0.));
        b.top = b.top.clamp(0., b.most(&p));
        let line = f64::from(b.row_high(p.wide));
        let from = (b.top / line) as usize;
        let to = ((b.top + f64::from(p.list.h)) / line).ceil() as usize;
        p.rows = from..to.min(b.say.rows.len());
        if p.list.h > 40. {
            p.thumb = thumb(p.list, b.top, b.most(&p))
        }
        // As wide as the widest in sight, so that they stand below each other.
        let own = |i: usize| {
            let acts = b.say.rows[i].acts.iter();
            acts.map(|a| r.line_width(&a.1, 12., 1).ceil() + 20.)
                .sum::<f32>()
        };
        if !b.is_one() {
            p.acts = p.rows.clone().map(own).fold(0., f32::max)
        }
        for i in p.rows.clone().filter(|_| !b.is_one()) {
            let row = b.whole(&p, i);
            let two = b.say.rows[i].two.is_some();
            let y = if two && !p.wide {
                row.y + 9.
            } else {
                row.mid() - SMALL / 2.
            };
            let mut x = row.right() - INSET - BETWEEN - own(i);
            for (k, (_, name)) in b.say.rows[i].acts.iter().enumerate() {
                let w = r.line_width(name, 12., 1).ceil() + 20.;
                let whole = Rect::new(x, y, w, SMALL);
                x += w;
                // Under the head and the foot nothing is pressed.
                if whole.y >= p.list.y - SMALL / 2. && whole.foot() <= p.list.foot() + SMALL / 2. {
                    p.buttons.push(Button {
                        press: Some(Press::Act(i, k)),
                        at: whole,
                        name: name.clone(),
                    })
                }
            }
        }
        p.acts += BETWEEN;
        p.buttons
            .extend(found.into_iter().map(|(i, at, name)| Button {
                press: Some(Press::Foot(i)),
                at,
                name,
            }));
        p
    }

    /// The pictures of the files on the sheet that are not there yet.
    pub(crate) fn unseen_of_ledger(&self) -> Option<Iconless> {
        let (b, l) = (self.ledger()?, self.layout.ledger.as_ref()?);
        let shared = self.shared.borrow();
        let list = &b.say.list;
        let rows = l.rows.clone().filter_map(|i| b.say.rows.get(i)?.two);
        let wanted = |i: &u32| {
            let e = *i as usize;
            !list.is(e, FOLDER)
                && !list.is(e, AWAY)
                && !b.pictures.contains_key(i)
                && !shared.bare.contains(list.extension(list.kind(e)))
        };
        let files = rows.flatten().filter(wanted);
        let files: Vec<_> = files
            .filter_map(|i| Some((i, b.say.paths.get(i as usize)?.clone())))
            .filter(|(_, path)| shared.may_look(path))
            .collect();
        (!files.is_empty()).then(|| Iconless {
            list: list.clone(),
            px: Ledger::px(self.scale),
            files,
        })
    }
    /// One of those came. False when it is not for the sheet.
    pub(crate) fn picture_of_ledger(
        &mut self,
        list: &Arc<Listing>,
        entry: u32,
        px: u32,
        image: &Option<Arc<Image>>,
        came: Option<f64>,
    ) -> bool {
        let Some(b) = &mut self.ledger else {
            return false;
        };
        if !Arc::ptr_eq(&b.say.list, list) {
            return false;
        }
        let picture = Picture::of(list, entry, px, image, came);
        b.pictures.insert(entry, picture);
        true
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::tests::*;

    pub(crate) fn acts(all: &[(Act, &str)]) -> Acts {
        all.iter().map(|(a, n)| (*a, String::from(*n))).collect()
    }
    /// Files that all have a name that is taken: name, and of each of the two
    /// its size and its day.
    pub(crate) fn taken(files: &[(&str, [(u64, i64); 2])]) -> Sayings {
        let acts = acts(&[
            (Act::Pick(Pick::Both), "Keep both"),
            (Act::Pick(Pick::Replace), "Replace"),
            (Act::Pick(Pick::Skip), "Skip"),
        ]);
        let two = files
            .iter()
            .flat_map(|(n, two)| two.map(|t| (*n, t.0, t.1, 0)));
        let row = |i: usize| Row {
            id: i as u32 + 7,
            name: files[i].0.into(),
            more: "Photos".into(),
            acts: acts.clone(),
            two: Some([i as u32 * 2, i as u32 * 2 + 1]),
        };
        Sayings {
            number: 5,
            title: "These files already exist".into(),
            rows: (0..files.len()).map(row).collect(),
            list: Arc::new(Listing::sample(two)),
            paths: files
                .iter()
                .flat_map(|f| [f.0.into(), f.0.into()])
                .collect(),
            asks: true,
            ..Default::default()
        }
    }
    const DAY: i64 = 864_000_000_000;
    fn three() -> Sayings {
        taken(&[
            ("a.txt", [(10, 9 * DAY), (20, 8 * DAY)]),
            ("b.txt", [(10, 8 * DAY), (10, 8 * DAY)]),
            ("c.txt", [(30, 7 * DAY), (20, 8 * DAY)]),
        ])
    }
    fn stage(say: Sayings) -> Stage {
        let mut s = Stage::new();
        s.show(r"C:\a", &[("one", 1, 1, 0)]);
        s.f.motion = false;
        s.f.say(say);
        s.f.lay();
        s.f.wants();
        s
    }
    fn answers(s: &mut Stage) -> Vec<(u32, Pick)> {
        let all = s.f.wants();
        let mut all = all.into_iter().filter_map(|w| match w {
            Want::Answer(5, all) => Some(all),
            _ => None,
        });
        all.next().expect("answers")
    }
    fn letter(s: &mut Stage, c: char, m: Mods) {
        s.f.key(Key::Letter(c), m, false);
        s.f.letter(c);
        s.f.lay()
    }

    #[test]
    fn figures_answer_one_after_another_and_enter_sends_them() {
        let mut s = stage(three());
        letter(&mut s, '1', NONE);
        assert_eq!(s.f.ledger().unwrap().at, 1);
        letter(&mut s, '3', NONE);
        letter(&mut s, '2', NONE);
        assert!(s.f.wants().is_empty(), "nothing goes by itself");
        s.f.key(Key::Enter, NONE, false);
        let all = [(7, Pick::Both), (8, Pick::Skip), (9, Pick::Replace)];
        assert_eq!(answers(&mut s), all);
        assert!(s.f.ledger().is_none());
    }
    #[test]
    fn enter_goes_to_what_has_no_answer_and_ctrl_answers_all() {
        let mut s = stage(three());
        s.f.key(Key::Down, NONE, false);
        letter(&mut s, '1', NONE);
        s.f.key(Key::Enter, NONE, false);
        assert_eq!(s.f.ledger().unwrap().at, 2);
        assert!(s.f.wants().is_empty());
        letter(&mut s, '2', CTRL);
        s.f.key(Key::Enter, NONE, false);
        let all = [7, 8, 9].map(|i| (i, Pick::Replace));
        assert_eq!(answers(&mut s), all)
    }
    #[test]
    fn the_same_files_are_left_out_together() {
        let mut s = stage(three());
        let b = s.f.ledger().unwrap();
        assert_eq!(b.same, [1]);
        assert_eq!(b.marks(0), [(true, false), (false, true)]);
        assert_eq!(b.marks(1), [(false, false); 2]);
        assert_eq!(b.marks(2), [(false, true), (true, false)]);
        let same = b.foot().iter().position(|f| f.0 == Does::Same).unwrap();
        s.f.press_ledger(Press::Foot(same));
        let b = s.f.ledger().unwrap();
        assert_eq!((b.picked(1), b.undecided()), (Some(Pick::Skip), 2));
        // Going on is not there before all have an answer.
        let go = b.foot().len() - 1;
        s.f.press_ledger(Press::Foot(go));
        assert!(s.f.wants().is_empty() && s.f.ledger().is_some());
    }
    #[test]
    fn escape_ends_what_has_not_begun_and_puts_off_the_rest() {
        let mut s = stage(three());
        s.f.key(Key::Escape, NONE, false);
        let wants = s.f.wants();
        assert!(matches!(wants[..], [Want::Step(5, Step::Cancel)]));
        assert!(s.f.ledger().is_none());
        let mut s = stage(Sayings {
            begun: true,
            ..three()
        });
        s.f.key(Key::Escape, NONE, false);
        assert!(s.f.wants().is_empty() && s.f.ledger().is_none());
    }
    #[test]
    fn one_question_has_its_answers_for_buttons() {
        let one = |acts| Sayings {
            rows: vec![Row {
                acts,
                ..three().rows[0].clone()
            }],
            ..three()
        };
        let mut s = stage(one(three().rows[0].acts.clone()));
        s.f.key(Key::Enter, NONE, false);
        assert_eq!(answers(&mut s), [(7, Pick::Both)]);
        // The keyboard never begins on what destroys something.
        let mut s = stage(one(acts(&[
            (Act::Pick(Pick::Skip), "Keep it"),
            (Act::Pick(Pick::Yes), "Delete for good"),
        ])));
        assert_eq!(s.f.ledger_stop(), Some(Press::Foot(0)));
        s.f.key(Key::Enter, NONE, false);
        assert_eq!(answers(&mut s), [(7, Pick::Skip)]);
    }
    #[test]
    fn fifty_thousand_questions_are_as_quick_as_three() {
        let names: Vec<String> = (0..50_000).map(|i| format!("{i}.txt")).collect();
        let files: Vec<_> = names.iter().map(|n| (&**n, [(1, 2), (2, 1)])).collect();
        let mut s = stage(taken(&files));
        let b = s.f.layout.ledger.as_ref().unwrap();
        assert!(b.rows.len() < 40, "only what is in sight is laid");
        s.f.key(Key::End, NONE, false);
        s.f.lay();
        assert_eq!(s.f.layout.ledger.as_ref().unwrap().rows.end, 50_000);
        letter(&mut s, '1', CTRL);
        s.f.key(Key::Enter, NONE, false);
        assert_eq!(answers(&mut s).len(), 50_000)
    }
    /// The largest text on a small display: what tells the two files of a
    /// question apart is in sight all the same.
    #[test]
    fn a_very_low_window_has_room_for_a_question() {
        let mut s = stage(three());
        s.f.size = (546., 307.);
        s.f.lay();
        let b = s.f.ledger.as_ref().unwrap();
        let l = s.f.layout.ledger.as_ref().unwrap();
        let row = b.whole(l, 0);
        assert!(b.sides(l, row).iter().all(|r| r.foot() <= l.list.foot()));
        assert!(l.at.foot() <= 307. && l.at.y >= s.f.layout.panes[0].sheet.y);
        // Nothing below it can be pressed.
        let foot = (l.at.x + 1., 300.);
        assert_eq!(s.f.spot(foot), Some(Spot::Ledger(Press::Sheet)));
        // With more room it lies over the files alone.
        s.f.size = (900., 600.);
        s.f.lay();
        let (l, list) = (
            s.f.layout.ledger.as_ref().unwrap(),
            s.f.layout.panes[0].list,
        );
        assert!(l.at.y > list.y && l.at.foot() < list.foot())
    }
    #[test]
    fn it_goes_with_its_folder_and_answers_nothing() {
        let mut s = stage(three());
        s.f.show(std::path::Path::new(r"C:\b"), vec![]);
        s.answer(&[("x", 1, 1, 0)]);
        s.f.lay();
        assert!(s.f.ledger().is_none() && s.f.wants().is_empty())
    }
}
