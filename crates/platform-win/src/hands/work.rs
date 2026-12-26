//! Working one control: is it still what it was, may it be worked, which
//! pattern does it, and what followed. A pattern is used once. Where an app
//! gave no answer it may still have done it, so that is never tried again.
// UI Automation's own names for its states.
#![allow(non_upper_case_globals)]
use super::{
    list::{self, Seen, FRESH},
    typing, words, *,
};
use std::{collections::HashMap, time::Instant};
use windows::core::{Result as Told, BSTR};

/// How long a change may take to be seen, and in a window nobody sees:
/// a hidden Chromium page tells it after 0.8 to 0.9 seconds.
const FOLLOWS: Duration = Duration::from_millis(500);
const FOLLOWS_HIDDEN: Duration = Duration::from_millis(1500);
/// When the rest of the page is looked at for what a press did.
const PAGE: Duration = Duration::from_millis(120);
/// A page read before a press is good for so long.
const BASE: Duration = Duration::from_secs(3);

/// One pattern of UI Automation, or the older interface behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Door {
    Invoke,
    Toggle,
    Select,
    Expand,
    Value,
    Range,
    Scroll,
    Legacy,
    LegacyValue,
}
/// The doors for a work, the right one first.
fn doors(work: &Work, s: &Seen) -> Vec<Door> {
    use Door::*;
    let o = s.offers;
    let legacy = |fits: bool| o.legacy && fits;
    let all: &[(Door, bool)] = &match (work, s.kind) {
        (Work::Press, Kind::Choice | Kind::Tab) => vec![
            (Select, o.select),
            (Invoke, o.invoke),
            (Legacy, legacy(true)),
        ],
        // Its state says at once what came of it.
        (Work::Press, Kind::Switch) if o.toggle => vec![(Toggle, true)],
        (Work::Press, _) => vec![
            (Invoke, o.invoke),
            (Toggle, o.toggle),
            (Select, o.select),
            (Expand, o.expand),
            (Legacy, legacy(true)),
        ],
        // Chosen can only be switched on: another one switches it off.
        (Work::Switch(true), Kind::Choice) => vec![(Select, o.select)],
        // Without a state to read nobody knows which way a press goes.
        (Work::Switch(_), kind) => vec![(Toggle, o.toggle), (Legacy, legacy(kind == Kind::Switch))],
        (Work::Write(_), Kind::Slider) => vec![(Range, o.range), (LegacyValue, true)],
        (Work::Write(_), _) => vec![(Value, o.value && !o.read_only)],
        (Work::Choose, _) => vec![
            (Select, o.select),
            (Invoke, o.invoke),
            (Legacy, legacy(true)),
        ],
        (Work::Open, kind) => vec![
            (Expand, o.expand),
            (Legacy, legacy(kind == Kind::Picker)),
            (Invoke, o.invoke),
        ],
        (Work::Reveal, _) => vec![(Scroll, o.scroll)],
    };
    all.iter().filter(|(_, is)| *is).map(|(d, _)| *d).collect()
}
/// What Windows says when a pattern was not used at all. After any other
/// error it may have been.
fn untouched(e: &windows::core::Error) -> bool {
    const NOT_NOW: u32 = 0x8013_1509;
    const NOT_THIS: u32 = 0x8004_0204;
    matches!(
        e.code().0 as u32,
        NOT_NOW | NOT_THIS | UIA_E_ELEMENTNOTENABLED | 0x8000_4001
    )
}
fn number(text: &str) -> Option<f64> {
    let text = text.trim().trim_end_matches('%').trim_end();
    text.replace(',', ".")
        .parse()
        .ok()
        .filter(|n: &f64| n.is_finite())
}
/// The same words, whatever an app did to their breaks and marks: a phone
/// number gets its dashes.
fn same(a: &str, b: &str) -> bool {
    let bare = |s: &str| {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .collect::<String>()
    };
    typing::harmless(a) == typing::harmless(b) || (!bare(a).is_empty() && bare(a) == bare(b))
}
/// How the older interface says that something is on.
const CHECKED: u32 = 0x10;
const PRESSED: u32 = 0x8;

struct Pattern<'a>(&'a IUIAutomationElement);
impl Pattern<'_> {
    fn get<T: windows::core::Interface>(&self, id: UIA_PATTERN_ID) -> Told<T> {
        unsafe { self.0.GetCurrentPatternAs(id) }
    }
    fn legacy(&self) -> Told<IUIAutomationLegacyIAccessiblePattern> {
        self.get(UIA_LegacyIAccessiblePatternId)
    }
    /// The state a door changes, as it is now.
    fn state(&self, door: Door) -> Told<State> {
        let either = |on: bool, yes: State, no: State| if on { yes } else { no };
        unsafe {
            Ok(match door {
                Door::Toggle => match self
                    .get::<IUIAutomationTogglePattern>(UIA_TogglePatternId)?
                    .CurrentToggleState()?
                {
                    ToggleState_On => State::On,
                    ToggleState_Off => State::Off,
                    _ => State::Mixed,
                },
                Door::Select => either(
                    self.get::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)?
                        .CurrentIsSelected()?
                        .as_bool(),
                    State::Chosen,
                    State::None,
                ),
                Door::Expand => list::expanded(Some(
                    self.get::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId)?
                        .CurrentExpandCollapseState()?
                        .0,
                )),
                Door::Range => {
                    let range =
                        self.get::<IUIAutomationRangeValuePattern>(UIA_RangeValuePatternId)?;
                    list::level(Some(range.CurrentValue()?), Some(range.CurrentMaximum()?))
                }
                Door::Scroll => either(
                    self.0.CurrentIsOffscreen()?.as_bool(),
                    State::Closed,
                    State::Open,
                ),
                Door::Legacy => either(
                    self.legacy()?.CurrentState()? & (CHECKED | PRESSED) != 0,
                    State::On,
                    State::Off,
                ),
                Door::LegacyValue => State::At(self.legacy()?.CurrentValue()?.to_string()),
                Door::Invoke | Door::Value => return Err(E_NOTIMPL.into()),
            })
        }
    }
    fn act(&self, door: Door, work: &Work) -> Told<()> {
        let words = match work {
            Work::Write(text) => text.as_str(),
            _ => "",
        };
        unsafe {
            match door {
                Door::Invoke => self
                    .get::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?
                    .Invoke(),
                Door::Toggle => self
                    .get::<IUIAutomationTogglePattern>(UIA_TogglePatternId)?
                    .Toggle(),
                Door::Select => self
                    .get::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId)?
                    .Select(),
                Door::Expand => self
                    .get::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId)?
                    .Expand(),
                Door::Value => self
                    .get::<IUIAutomationValuePattern>(UIA_ValuePatternId)?
                    .SetValue(&BSTR::from(words)),
                Door::Range => {
                    let range =
                        self.get::<IUIAutomationRangeValuePattern>(UIA_RangeValuePatternId)?;
                    let to = number(words).unwrap_or_default();
                    // Beyond its ends some apps give an error, others
                    // something of their own.
                    let to = to.max(range.CurrentMinimum()?).min(range.CurrentMaximum()?);
                    range.SetValue(to)
                }
                Door::Scroll => self
                    .get::<IUIAutomationScrollItemPattern>(UIA_ScrollItemPatternId)?
                    .ScrollIntoView(),
                Door::Legacy => self.legacy()?.DoDefaultAction(),
                Door::LegacyValue => {
                    let to = number(words).unwrap_or_default();
                    self.legacy()?
                        .SetValue(&windows::core::HSTRING::from(to.to_string()))
                }
            }
        }
    }
}
/// What a level is, without its end.
fn level(state: &State) -> Option<f64> {
    match state {
        State::At(text) => number(text.split(" of ").next()?),
        _ => None,
    }
}

/// The windows of an app that can be seen.
pub(super) fn windows_of(pid: u32) -> Vec<isize> {
    struct Look(u32, Vec<isize>);
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> windows::core::BOOL {
        let look = &mut *(l.0 as *mut Look);
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == look.0 && IsWindowVisible(h).as_bool() {
            look.1.push(h.0 as isize);
        }
        true.into()
    }
    let mut look = Look(pid, Vec::new());
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&raw mut look as isize));
    }
    look.1
}

/// Whether a window of the app came or went. Asks the app nothing.
fn came_or_went(ward: &Ward, before: &[isize]) -> Option<Change> {
    let now = windows_of(ward.app.pid);
    if now.iter().any(|w| !before.contains(w)) {
        return Some(Change::Opened);
    }
    before
        .iter()
        .any(|w| !now.contains(w))
        .then_some(Change::Closed)
}
/// What one look for a change says.
enum Poll {
    So,
    NotYet,
    /// The app does not answer.
    Stuck,
}
impl Poll {
    fn so(is: bool) -> Self {
        if is {
            Self::So
        } else {
            Self::NotYet
        }
    }
}

/// The programs Sable has written into lately, and how the words began. It
/// outlives the hands, which rest after half a minute: what was written does
/// not.
static FILLED: Mutex<Vec<(u32, Instant, String)>> = Mutex::new(Vec::new());
/// How long what was written counts as standing there. By then the person has
/// seen it, or sent it.
const STANDS: Duration = Duration::from_secs(300);
/// So many letters of a text are enough to know it by in a title.
const BEGINS: usize = 24;

/// Whether something in this program may still have Sable's words in it. The
/// menu of a window can be a window of its own, so it counts for all of them.
pub(super) fn filled(pid: u32) -> bool {
    let all = FILLED.lock().unwrap_or_else(|e| e.into_inner());
    all.iter()
        .any(|(p, at, _)| *p == pid && at.elapsed() < STANDS)
}
fn sent(pid: u32) {
    let mut all = FILLED.lock().unwrap_or_else(|e| e.into_inner());
    all.retain(|(p, at, _)| *p != pid && at.elapsed() < STANDS);
}
/// Remembers words in a field. A search is nothing that anybody sends.
fn fill(ward: &Ward, s: &Seen, text: &str) {
    const MOST: usize = 32;
    if list::blank(text) || words::search_box(&s.name, &s.id) {
        return;
    }
    let first = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
    let begins = list::tidy(first).chars().take(BEGINS).collect();
    let mut all = FILLED.lock().unwrap_or_else(|e| e.into_inner());
    all.retain(|(_, at, _)| at.elapsed() < STANDS);
    if all.len() >= MOST {
        all.remove(0);
    }
    all.push((ward.app.pid, Instant::now(), begins));
}
/// Whether a window is another than the one that was read, by its title. A
/// letter or a note is called by its first words, and those were Sable's.
fn moved(pid: u32, was: &str, is: &str) -> bool {
    let is = still(is);
    let ours = || {
        let all = FILLED.lock().unwrap_or_else(|e| e.into_inner());
        all.iter().any(|(p, at, begins)| {
            let telling = begins.chars().count() > 2;
            *p == pid && at.elapsed() < STANDS && telling && is.starts_with(begins.as_str())
        })
    };
    still(was) != is && !ours()
}

/// A window, and all that can be used in it.
type Around = (IUIAutomationElement, Vec<Seen>);
/// The control a step is about.
struct Meant {
    ward: Ward,
    s: Seen,
    /// The list it is in now, and its number there.
    at: (u32, u16),
    /// Read just now, where it was.
    around: Option<Around>,
}
/// What the question about a step is made of, apart from its control.
struct Question<'a> {
    ward: &'a Ward,
    /// What is in the field.
    old: Option<&'a str>,
    around: Option<&'a Around>,
    yes: Option<&'a Asked>,
    /// The control offers a way to do it. Nobody is asked about what cannot
    /// be done.
    way: bool,
}

impl Hands {
    /// The control behind a number, if it is still what it was.
    fn again(&self, view: u32, on: u16, terms: &Terms) -> Done<(Ward, Seen)> {
        let held = self.held.as_ref().ok_or(Why::Old)?;
        if held.id != view || held.at.elapsed() > FRESH {
            return Err(Why::Old);
        }
        let ward = ward(held.app, &terms.excluded)?;
        self.root(&ward, terms)?;
        let old = (on as usize)
            .checked_sub(1)
            .and_then(|i| held.items.get(i))
            .ok_or(Why::Changed)?;
        // The same control, asked anew. One that is gone has nothing to say.
        let now = unsafe { old.el.BuildUpdatedCache(&self.ask) }
            .map_err(fault)
            .map(list::seen)?
            .ok_or(Why::Changed)?;
        if now.password {
            return Err(Why::Password);
        }
        // A list gives its rows to other entries as it moves.
        if now.name != old.name || now.kind != old.kind || now.id != old.id {
            return Err(Why::Changed);
        }
        if !now.enabled {
            return Err(Why::Disabled);
        }
        Ok((ward, now))
    }

    /// The control the person said yes to. The list it was in may be old by
    /// then, and the hands themselves may have been gone in between, so it is
    /// looked for by the number Windows gave it and by nothing that another
    /// control can have as well.
    fn meant(&mut self, view: u32, on: u16, yes: &Asked, terms: &Terms) -> Done<Meant> {
        let ward = ward(yes.app, &terms.excluded)?;
        let root = self.root(&ward, terms)?;
        self.wake(&ward, &root, terms)?;
        let all = self.read(&ward, &root)?;
        let is = |s: &&Seen| s.kind == yes.kind && list::identity(&s.el) == yes.control;
        let s = match all.iter().find(is) {
            Some(s) if !yes.control.is_empty() && s.short() == yes.name => s.clone(),
            _ => return Err(Why::Changed),
        };
        let page = all.iter().map(Seen::trace).collect();
        let held = self.held.as_mut().filter(|h| {
            let there = (on as usize).checked_sub(1).and_then(|i| h.items.get(i));
            h.id == view
                && h.at.elapsed() < FRESH
                && there.is_some_and(|t| list::identity(&t.el) == yes.control)
        });
        let at = match held {
            Some(held) => {
                (held.page, held.read) = (Some(page), Instant::now());
                (view, on)
            }
            None => {
                let view = self.hold(&ward, vec![s.clone()], Some(page), None, 0, terms);
                (view.id, 1)
            }
        };
        Ok(Meant {
            ward,
            s,
            at,
            around: Some((root, all)),
        })
    }

    pub(super) fn work(
        &mut self,
        view: u32,
        on: u16,
        work: &Work,
        yes: Option<&Asked>,
        terms: &Terms,
    ) -> Done<Worked> {
        if terms.stopped() {
            return Ok(Worked::Stopped { typed: 0 });
        }
        let Meant {
            ward,
            mut s,
            at,
            around,
        } = match yes {
            Some(yes) => self.meant(view, on, yes, terms)?,
            None => {
                let (ward, s) = self.again(view, on, terms)?;
                Meant {
                    ward,
                    s,
                    at: (view, on),
                    around: None,
                }
            }
        };
        // What opens and closes a part of a window is a switch to some apps.
        let work = if *work == Work::Open && s.kind == Kind::Switch && !s.offers.expand {
            &Work::Switch(true)
        } else {
            work
        };
        // It may be done and only not seen. Pressed again it would be undone.
        let unsure = (ward.app, s.kind, s.name.clone(), s.id.clone());
        if !ward.hidden {
            self.unsure.retain(|u| u.0 != ward.app);
        } else if self.unsure.contains(&unsure) {
            return Err(Why::Asleep);
        }
        let name = s.short();
        let writes = matches!(work, Work::Write(_));
        let field = writes && s.kind != Kind::Slider;
        let old = if field { list::text(&s.el) } else { None };
        if field {
            let full = old.as_ref().is_some_and(|t| !list::blank(t));
            s.state = if full { State::Full } else { State::Empty };
        } else if s.classic && !classic::quiet(&self.uia, &s.el, s.kind) {
            // What is left of these would be a click.
            s.offers.invoke = false;
            s.offers.legacy = false;
            s.offers.expand &= s.kind != Kind::Entry;
        }
        // A page can turn a link round while somebody thinks about it.
        if s.is_link() {
            s.leads = self.leads(&s.el);
        }
        let mut doors = doors(work, &s);
        let question = Question {
            ward: &ward,
            old: old.as_deref(),
            around: around.as_ref(),
            yes,
            way: field || !doors.is_empty(),
        };
        if let Some(asks) = self.asks(&question, &s, work, terms)? {
            return Ok(asks);
        }
        if field && s.offers.read_only {
            return Err(Why::ReadOnly);
        }
        if field && s.offers.keys {
            let (view, on) = at;
            return Ok(Worked::Keys { name, view, on });
        }
        let door = *doors.first().ok_or(Why::NoWay)?;
        // What was free because it only shows something, or can be put back,
        // is not pressed where that fails.
        let presses = |d: &Door| matches!(d, Door::Invoke | Door::Legacy);
        if yes.is_none() && !presses(&door) {
            let known = ward.asks(s.about(&Work::Press, None), &Work::Press, terms);
            if known != Care::Free {
                doors.retain(|d| !presses(d));
            }
        }
        if s.kind == Kind::Slider && writes {
            let Work::Write(text) = work else {
                return Err(Why::NoWay);
            };
            number(text).ok_or(Why::NoWay)?;
        }
        let done = match (work, door) {
            (Work::Write(text), Door::Value) => {
                if old.as_deref() == Some(text) {
                    return Ok(Worked::Already { name });
                }
                self.write(&ward, &s, text, old, terms)
            }
            (_, Door::Invoke) => self.press(&ward, &s, work, terms),
            (Work::Press, Door::Legacy) => self.press_by(&ward, &s, work, door, terms),
            _ => self.set(&ward, &s, work, &doors, terms),
        }?;
        if ward.hidden && matches!(done, Worked::Unseen { .. }) {
            self.unsure.push(unsure);
        }
        if matches!(done, Worked::Seen { .. } | Worked::Unseen { .. }) {
            match work {
                Work::Write(text) if field => fill(&ward, &s, text),
                // The person has seen what stands there and let it go.
                Work::Press if yes.is_some() => sent(ward.app.pid),
                _ => {}
            }
        }
        self.remember(&ward, &s, &done);
        Ok(done)
    }
    /// The question a step needs, if it needs one and has no yes to just
    /// this. `work` is what the step comes to with this control.
    fn asks(&self, q: &Question, s: &Seen, work: &Work, terms: &Terms) -> Done<Option<Worked>> {
        if self.strip && *work == Work::Choose && s.kind == Kind::Tab {
            return Ok(None);
        }
        let window = list::tidy(&title(q.ward.window()));
        // Nobody hears of what is searched for, and a level is no word.
        let words = match work {
            Work::Write(_) if s.kind == Kind::Slider => false,
            Work::Write(text) => !list::blank(text) && !words::search_box(&s.name, &s.id),
            _ => false,
        };
        let told = terms.window.as_ref().filter(|_| words);
        let risk = match q.ward.care(&self.uia, s, work, terms) {
            Care::Never(why) => return Err(why),
            Care::Free if told.is_some_and(|t| moved(q.ward.app.pid, t, &window)) => Risk::Moved,
            Care::Free => return Ok(None),
            Care::Ask(_) if !q.way => return Err(Why::NoWay),
            Care::Ask(risk) => risk,
        };
        let twin = match q.around {
            Some((root, all)) => self.twin(root, all, s),
            None => {
                let root = self.root(q.ward, terms)?;
                let all = self.read(q.ward, &root)?;
                self.twin(&root, &all, s)
            }
        };
        let now = Asked {
            app: q.ward.app,
            control: list::identity(&s.el),
            name: s.short(),
            kind: s.kind,
            risk,
            work: work.clone(),
            window,
            twin,
            holds: q.old.map(str::to_owned),
            leads: s.leads.clone(),
        };
        Ok(match q.yes {
            Some(yes) if yes.covers(&now) => None,
            _ => Some(Worked::Asks(Box::new(now))),
        })
    }
    pub(super) fn holds(
        &mut self,
        app: App,
        fields: &[(String, Kind)],
        terms: &Terms,
    ) -> Done<Vec<Option<String>>> {
        let ward = ward(app, &terms.excluded)?;
        let root = self.root(&ward, terms)?;
        self.wake(&ward, &root, terms)?;
        let all = self.read(&ward, &root)?;
        Ok(fields
            .iter()
            .map(|(name, kind)| {
                let mut there = all.iter().filter(|s| s.kind == *kind && s.short() == *name);
                // With two of them nobody knows which is meant.
                match (there.next(), there.next()) {
                    (Some(s), None) => list::text(&s.el).map(|text| typing::harmless(&text)),
                    _ => None,
                }
            })
            .collect())
    }
    /// A way that led to a change that was seen is kept, and one that led
    /// nowhere is counted.
    fn remember(&mut self, ward: &Ward, s: &Seen, done: &Worked) {
        let Some((place, wish)) = self.held.as_ref().and_then(|h| h.wish.clone()) else {
            return;
        };
        match done {
            Worked::Seen { .. } | Worked::Already { .. } => {
                self.ways.learn(place, ward.version, wish, &s.id, s.kind)
            }
            Worked::Unseen { .. } => self.ways.fail(&place, wish),
            _ => {}
        }
    }
    fn follows(&self, ward: &Ward) -> Duration {
        if ward.hidden {
            FOLLOWS_HIDDEN
        } else {
            FOLLOWS
        }
    }

    /// A control whose own state says what came of it.
    fn set(
        &mut self,
        ward: &Ward,
        s: &Seen,
        work: &Work,
        doors: &[Door],
        terms: &Terms,
    ) -> Done<Worked> {
        let name = s.short();
        let pattern = Pattern(&s.el);
        for &door in doors {
            if door == Door::Invoke {
                return self.press(ward, s, work, terms);
            }
            // Nothing is changed that cannot be read.
            let before = match pattern.state(door).map_err(fault) {
                Ok(state) => state,
                Err(Why::Hangs) => return Err(Why::Hangs),
                Err(_) => continue,
            };
            let right = |now: &State| match work {
                Work::Switch(on) => *now == if *on { State::On } else { State::Off },
                Work::Choose => *now == State::Chosen,
                Work::Open | Work::Reveal => *now == State::Open,
                Work::Write(to) => {
                    level(now).zip(number(to)).is_some_and(|(is, to)| {
                        // As near as the steps of the slider let it.
                        (is - to).abs() < 0.51 || *now != before
                    })
                }
                Work::Press => *now != before,
            };
            // For a press that is true only after it.
            let already = match work {
                Work::Press => matches!(
                    (door, &before),
                    (Door::Select, State::Chosen) | (Door::Expand, State::Open)
                ),
                Work::Write(to) => level(&before)
                    .zip(number(to))
                    .is_some_and(|(is, to)| (is - to).abs() < 0.01),
                // A picker of the older kind says nothing of being open.
                Work::Open if door == Door::Legacy => false,
                _ => right(&before),
            };
            if already {
                return Ok(Worked::Already { name });
            }
            if door == Door::Legacy && *work == Work::Open {
                return self.press_by(ward, s, work, door, terms);
            }
            // Three states go round: on, partly, off. Each is seen before
            // the next, so the second time is not blind.
            let mut last = before.clone();
            let turns = if door == Door::Toggle && matches!(work, Work::Switch(_)) {
                2
            } else {
                1
            };
            for turn in 0..turns {
                if turn == 0 && terms.stopped() {
                    return Ok(Worked::Stopped { typed: 0 });
                }
                let done = if door == Door::Select && s.classic {
                    classic::choose(&self.uia, &s.el, || pattern.act(door, work))
                } else {
                    pattern.act(door, work)
                };
                match done {
                    Err(e) if turn == 0 && untouched(&e) => break,
                    Err(e) if fault(e.clone()) == Why::Hangs => {
                        return Ok(Worked::Unseen { name });
                    }
                    _ => {}
                }
                let was = last.clone();
                self.until(ward, terms, || {
                    match pattern.state(door).map_err(fault) {
                        Ok(now) => last = now,
                        Err(Why::Hangs) => return Poll::Stuck,
                        Err(_) => {}
                    }
                    Poll::so(right(&last) || last != was)
                });
                if right(&last) {
                    return Ok(Worked::Seen {
                        name,
                        back: back(work, &before),
                        change: Change::State {
                            before: said(door, &before),
                            after: said(door, &last),
                        },
                    });
                }
                if last == was || turn + 1 == turns {
                    return Ok(Worked::Unseen { name });
                }
            }
        }
        Err(Why::NoWay)
    }
    /// Asks every few milliseconds until it is so, the time is over or it is
    /// stopped. Whether it was so. An app that got stuck is asked once.
    fn until(&self, ward: &Ward, terms: &Terms, mut so: impl FnMut() -> Poll) -> bool {
        let start = Instant::now();
        let end = self.follows(ward);
        loop {
            match so() {
                Poll::So => return true,
                Poll::Stuck => return false,
                Poll::NotYet => {}
            }
            let passed = start.elapsed();
            if passed >= end || terms.stopped() {
                return false;
            }
            // What answers does so at once. The rest is not asked as often.
            std::thread::sleep(Duration::from_millis(if passed < PAGE { 5 } else { 20 }));
        }
    }
    fn write(
        &mut self,
        ward: &Ward,
        s: &Seen,
        to: &str,
        old: Option<String>,
        terms: &Terms,
    ) -> Done<Worked> {
        let name = s.short();
        if terms.stopped() {
            return Ok(Worked::Stopped { typed: 0 });
        }
        if let Err(e) = Pattern(&s.el).act(Door::Value, &Work::Write(to.into())) {
            if untouched(&e) {
                return Err(Why::NoWay);
            }
            if fault(e) == Why::Hangs {
                return Ok(Worked::Unseen { name });
            }
        }
        let read = self.until(ward, terms, || {
            // Without an answer there is nothing to wait for.
            list::text(&s.el).map_or(Poll::Stuck, |now| {
                Poll::so(if list::blank(to) {
                    list::blank(&now)
                } else {
                    same(&now, to)
                })
            })
        });
        Ok(if read {
            written(name, old)
        } else {
            Worked::Unseen { name }
        })
    }
    fn press(&mut self, ward: &Ward, s: &Seen, work: &Work, terms: &Terms) -> Done<Worked> {
        self.press_by(ward, s, work, Door::Invoke, terms)
    }
    /// A button says nothing of itself. What follows is looked for in its
    /// name, in the windows of the app and in the rest of the page.
    fn press_by(
        &mut self,
        ward: &Ward,
        s: &Seen,
        work: &Work,
        door: Door,
        terms: &Terms,
    ) -> Done<Worked> {
        let name = s.short();
        let fresh = self
            .held
            .as_mut()
            .filter(|h| h.read.elapsed() < BASE)
            .and_then(|h| h.page.take());
        let page = match fresh {
            Some(page) => page,
            None => {
                let root = self.root(ward, terms)?;
                self.read(ward, &root)?.iter().map(Seen::trace).collect()
            }
        };
        let windows = windows_of(ward.app.pid);
        if terms.stopped() {
            return Ok(Worked::Stopped { typed: 0 });
        }
        let mut stuck = false;
        if let Err(e) = Pattern(&s.el).act(door, work) {
            if untouched(&e) {
                return Err(match fault(e) {
                    Why::Unreadable => Why::NoWay,
                    why => why,
                });
            }
            stuck = fault(e) == Why::Hangs;
        }
        let start = Instant::now();
        let mut looked = false;
        // An app that waits for the answer to its own question answers
        // nobody else, and the question is a window all the same.
        let mut change = came_or_went(ward, &windows);
        if change.is_none() && !stuck {
            self.until(ward, terms, || {
                change = match self.follow(ward, s, &windows) {
                    Ok(change) => change,
                    Err(_) => {
                        stuck = true;
                        return Poll::Stuck;
                    }
                };
                // The page is looked at twice at most: it costs the app its
                // own time.
                if change.is_none() && !looked && start.elapsed() >= PAGE {
                    looked = true;
                    change = self.turned(ward, &page, terms);
                }
                Poll::so(change.is_some())
            });
            if change.is_none() && !stuck && !terms.stopped() {
                change = self.turned(ward, &page, terms);
            }
        }
        Ok(match change {
            Some(change) => Worked::Seen {
                name,
                change,
                back: None,
            },
            None => Worked::Unseen { name },
        })
    }
    /// What the windows of the app and the control itself show. An error when
    /// the app does not answer any more.
    fn follow(&self, ward: &Ward, s: &Seen, windows: &[isize]) -> Done<Option<Change>> {
        if let Some(change) = came_or_went(ward, windows) {
            return Ok(Some(change));
        }
        let now = match unsafe { s.el.BuildUpdatedCache(&self.ask) }.map_err(fault) {
            Ok(el) => list::seen(el),
            Err(Why::Changed) => return Ok(Some(Change::Gone)),
            Err(Why::Hangs) => return Err(Why::Hangs),
            Err(_) => None,
        };
        let Some(now) = now else {
            return Ok(None);
        };
        if now.name != s.name {
            return Ok(Some(Change::Named(now.short())));
        }
        let state = |s: &Seen| {
            if s.enabled {
                s.trace().2
            } else {
                State::None
            }
        };
        let (before, after) = (state(s), state(&now));
        Ok(
            (before != after || now.enabled != s.enabled).then(|| Change::State {
                before: before.word().into(),
                after: if now.enabled {
                    after.word().into()
                } else {
                    "disabled".into()
                },
            }),
        )
    }
    /// What came to the page and what left it.
    fn turned(
        &self,
        ward: &Ward,
        before: &[(Kind, String, State)],
        terms: &Terms,
    ) -> Option<Change> {
        let root = self.root(ward, terms).ok()?;
        let now = self.read(ward, &root).ok()?;
        let mut count: HashMap<(Kind, String, &str), i32> = HashMap::new();
        for (kind, name, state) in before {
            *count
                .entry((*kind, name.clone(), state.word()))
                .or_default() -= 1;
        }
        let mut new = Vec::new();
        let traces: Vec<_> = now.iter().map(|s| (s, s.trace())).collect();
        for (s, (kind, name, state)) in &traces {
            let n = count
                .entry((*kind, name.clone(), state.word()))
                .or_default();
            *n += 1;
            if *n > 0 && new.len() < 5 {
                new.push(s.short());
            }
        }
        let gone = count.values().filter(|n| **n < 0).map(|n| -n).sum::<i32>() as usize;
        (gone > 0 || !new.is_empty()).then_some(Change::Page { new, gone })
    }

    pub(super) fn type_in(
        &mut self,
        letter: Letter,
        line: &dyn Hold,
        terms: &Terms,
        // Always `typing::write`, but for a test that has no keyboard.
        write: impl FnOnce(&mut Body, isize, &str, bool) -> typing::End,
    ) -> Done<Worked> {
        if terms.stopped() {
            return Ok(Worked::Stopped { typed: 0 });
        }
        let (ward, mut s) = self.again(letter.view, letter.on, terms)?;
        if s.kind != Kind::Field {
            return Err(Why::NoWay);
        }
        let old = list::text(&s.el);
        let full = old.as_ref().is_some_and(|t| !list::blank(t));
        s.state = if full { State::Full } else { State::Empty };
        let work = Work::Write(letter.text.clone());
        let question = Question {
            ward: &ward,
            old: old.as_deref(),
            around: None,
            yes: letter.yes.as_ref(),
            way: true,
        };
        if let Some(asks) = self.asks(&question, &s, &work, terms)? {
            return Ok(asks);
        }
        if s.offers.read_only {
            return Err(Why::ReadOnly);
        }
        let mut body = Body::new(self, &s.el, &ward.exe, line, terms);
        let end = write(&mut body, ward.app.window, &letter.text, full);
        if !matches!(end, typing::End::Not(_) | typing::End::Stopped(0)) {
            fill(&ward, &s, &letter.text);
        }
        let done = match end {
            typing::End::Seen => written(s.short(), old),
            typing::End::Unseen => Worked::Unseen { name: s.short() },
            typing::End::Stopped(typed) => {
                // The person was in the window, and nobody knows what they
                // did there. What goes on from here looks first.
                self.held = None;
                return Ok(Worked::Stopped { typed });
            }
            typing::End::Not(why) => return Err(why),
        };
        self.remember(&ward, &s, &done);
        Ok(done)
    }
}
fn written(name: String, old: Option<String>) -> Worked {
    let old = old.filter(|t| !list::blank(t)).unwrap_or_default();
    let was = if old.is_empty() {
        State::Empty
    } else {
        State::Full
    };
    Worked::Seen {
        name,
        change: Change::State {
            before: was.word().into(),
            after: "updated".into(),
        },
        back: Some(Work::Write(old)),
    }
}
/// What a state is called where the same two stand for something else.
fn said(door: Door, state: &State) -> String {
    match (door, state) {
        (Door::Scroll, State::Open) => "in view".into(),
        (Door::Scroll, _) => "out of view".into(),
        (Door::Select, State::None) => "not selected".into(),
        _ => state.word().into(),
    }
}
/// The step that takes one back.
fn back(work: &Work, before: &State) -> Option<Work> {
    match (work, before) {
        (Work::Switch(_), State::On) => Some(Work::Switch(true)),
        (Work::Switch(_), State::Off) => Some(Work::Switch(false)),
        (Work::Press, State::On | State::Off) => Some(Work::Switch(*before == State::On)),
        (Work::Write(_), State::At(_)) => level(before).map(|n| Work::Write(n.to_string())),
        _ => None,
    }
}

/// Puts the keyboard into a box of the window in front. UI Automation's own
/// way waits up to two seconds for Windows to say that it is there, and
/// nobody can stop it meanwhile. So the older interface is asked first.
pub(super) fn focus(el: &IUIAutomationElement, inside: impl Fn() -> bool) -> bool {
    const TAKE: i32 = 1;
    let there = |within: Duration| {
        let start = Instant::now();
        loop {
            if inside() {
                return true;
            }
            if start.elapsed() >= within {
                return false;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    };
    if Pattern(el)
        .legacy()
        .and_then(|l| unsafe { l.Select(TAKE) })
        .is_ok()
        && there(Duration::from_millis(300))
    {
        return true;
    }
    unsafe { el.SetFocus() }.is_ok() && there(FOLLOWS)
}

/// What is to be typed, and into which control of which list.
pub(super) struct Letter {
    pub view: u32,
    pub on: u16,
    pub text: String,
    pub yes: Option<Asked>,
}
/// The real world for [`typing::write`].
pub(super) struct Body<'a> {
    uia: &'a IUIAutomation,
    pub(super) el: &'a IUIAutomationElement,
    app: &'a str,
    line: &'a dyn Hold,
    terms: &'a Terms,
    watch: Option<typing::Watch>,
    pass: Option<Pass>,
    /// Events of Sable's own the watch must have heard.
    sent: u32,
}
impl<'a> Body<'a> {
    pub(super) fn new(
        hands: &'a Hands,
        el: &'a IUIAutomationElement,
        app: &'a str,
        line: &'a dyn Hold,
        terms: &'a Terms,
    ) -> Self {
        Self {
            uia: &hands.uia,
            el,
            app,
            line,
            terms,
            watch: None,
            pass: None,
            sent: 0,
        }
    }
    /// The line stands there for a while before a key is pressed, and the
    /// window may show something private by then.
    pub(super) fn still_open(&self, window: isize) -> Done<()> {
        let h = HWND(window as _);
        match closed(self.app, &class(h), &title(h), &self.terms.excluded) {
            Some(why) => Err(why),
            None => Ok(()),
        }
    }
}
impl typing::World for Body<'_> {
    fn still(&self) -> Duration {
        use windows::Win32::{
            System::SystemInformation::GetTickCount,
            UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO},
        };
        let mut last = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            if !GetLastInputInfo(&mut last).as_bool() {
                return Duration::ZERO;
            }
            Duration::from_millis(GetTickCount().wrapping_sub(last.dwTime).into())
        }
    }
    fn engaged(&self) -> bool {
        use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
        // From 0xE7 on come marks of input methods that some keyboards hold
        // down for good, and the key typed letters come as.
        if (1..0xE7).any(|key| unsafe { GetAsyncKeyState(key) } < 0) {
            return true;
        }
        let mut gui = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        // Nought is the thread in front.
        unsafe { GetGUIThreadInfo(0, &mut gui) }.is_ok()
            && gui.flags.0
                & (GUI_INMENUMODE.0 | GUI_POPUPMENUMODE.0 | GUI_SYSTEMMENUMODE.0 | GUI_INMOVESIZE.0)
                != 0
    }
    fn watch(&mut self) -> bool {
        self.watch = typing::Watch::set();
        self.watch.is_some()
    }
    fn unwatch(&mut self) {
        self.watch = None;
    }
    fn touched(&self) -> bool {
        self.watch.as_ref().is_none_or(typing::Watch::touched)
    }
    fn hears(&self) -> bool {
        self.watch.as_ref().is_some_and(|w| w.heard(self.sent))
    }
    fn take(&mut self, window: isize) -> Done<()> {
        let watch = self.watch.as_ref().ok_or(Why::Unwatched)?;
        // The line goes round a window that can be seen.
        crate::places::unfold(window)?;
        let pass = self.line.take(HWND(window as _), self.app)?;
        watch.guard(&pass);
        let fits = pass.0.window == window;
        self.pass = Some(pass);
        fits.then_some(()).ok_or(Why::Unshown)
    }
    fn told(&self) -> Option<Duration> {
        self.pass.as_ref().and_then(Pass::told)
    }
    fn end(&mut self, how: Ended) {
        if let Some(pass) = self.pass.take() {
            pass.end(how);
        }
    }
    fn keep_keys(&mut self) {
        if let Some(watch) = &self.watch {
            watch.keep_keys();
        }
    }
    fn front(&self) -> isize {
        typing::front()
    }
    fn bring(&mut self, window: isize) -> bool {
        let there = crate::places::front(window);
        if !there {
            crate::places::ask_for_the_person(HWND(window as _));
        }
        there
    }
    fn give_back(&mut self, window: isize) {
        if crate::places::front(window) {
            return;
        }
        if let Some(pass) = &self.pass {
            typing::nothing(pass);
            crate::places::front(window);
        }
    }
    fn enter(&mut self) -> bool {
        focus(self.el, || self.inside())
    }
    fn inside(&self) -> bool {
        unsafe {
            let Ok(mut at) = self.uia.GetFocusedElement() else {
                return false;
            };
            // A page may give the keyboard to a paragraph inside the box.
            let Ok(walker) = self.uia.RawViewWalker() else {
                return false;
            };
            for _ in 0..5 {
                if self
                    .uia
                    .CompareElements(self.el, &at)
                    .is_ok_and(|b| b.as_bool())
                {
                    return true;
                }
                match walker.GetParentElement(&at) {
                    Ok(parent) => at = parent,
                    Err(_) => return false,
                }
            }
        }
        false
    }
    fn choose_all(&mut self) -> bool {
        let Ok(pattern) = (unsafe {
            self.el
                .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
        }) else {
            return false;
        };
        let words = |range: IUIAutomationTextRange| -> Told<String> {
            Ok(typing::harmless(
                &unsafe { range.GetText(8000) }?.to_string(),
            ))
        };
        let all = || unsafe { pattern.DocumentRange() }.and_then(words);
        let chosen = || unsafe { pattern.GetSelection()?.GetElement(0) }.and_then(words);
        if unsafe { pattern.DocumentRange().and_then(|r| r.Select()) }.is_err() {
            return false;
        }
        // A page chooses them in its own time. Letters that come sooner are
        // put behind the old words.
        let start = Instant::now();
        while start.elapsed() < FOLLOWS {
            if all().is_ok_and(|all| chosen().is_ok_and(|chosen| chosen == all)) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }
    fn send(&mut self, block: &[u16]) -> bool {
        self.sent += 2 * block.len() as u32;
        self.pass.as_ref().is_some_and(|p| typing::send(p, block))
    }
    fn takes_shortcuts(&self) -> Done<()> {
        self.still_open(typing::front())?;
        unsafe {
            let at = self.uia.GetFocusedElement().map_err(fault)?;
            if !at.CurrentIsPassword().is_ok_and(|b| !b.as_bool()) {
                return Err(Why::Password);
            }
            // A command line inside an editor, and all it is made of.
            let walker = self.uia.RawViewWalker().map_err(fault)?;
            let mut at = Ok(at);
            for _ in 0..5 {
                let Ok(el) = at else { break };
                if words::command_line(&el.CurrentClassName().unwrap_or_default().to_string()) {
                    return Err(Why::Terminal);
                }
                at = walker.GetParentElement(&el);
            }
        }
        Ok(())
    }
    fn press_find(&mut self) -> bool {
        self.sent += typing::FIND;
        self.pass.as_ref().is_some_and(typing::send_find)
    }
    fn text(&self) -> Option<String> {
        list::text(self.el)
    }
    fn stopped(&self) -> bool {
        self.terms.stopped()
    }
    fn wait(&self, time: Duration) {
        std::thread::sleep(time);
    }
}
