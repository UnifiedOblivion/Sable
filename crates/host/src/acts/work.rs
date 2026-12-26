//! One act on a worker: from its class to the outcome that was read back.
//! Nothing here touches the window thread or Sable's own state.
use super::{
    already, asks, done, inside, later, not, pc::*, players, sounds, unseen, web, Made, OFF,
};
use crate::{
    desktop::{Ended, Forced, Leaving},
    media::asks::Back,
};
use platform_win::{
    discovery::Application,
    hands::{self, Terms, Why, Worked as Came},
    sound::{Change, Headset, Moved, Source},
    tune::{self, Kind, Part, Risk, Setting, Value, Want},
};
use std::{cell::OnceCell, path::Path, sync::Arc, time::Duration};
use voice::{
    acts::{Act, At, Class, Line, Offer, Outcome, Place, Power, Stop},
    apps::{self, Among, Apps, Found},
    links::{self, Folder, Link},
};

/// How often a state is looked at while an act waits for it.
pub const LOOK: Duration = Duration::from_millis(25);
/// How long a window may take to come forward or to change its size.
pub const FOLLOWS: Duration = Duration::from_millis(600);
/// How long an app may take to show its first window. Some start for longer.
/// Then the outcome says that it was started and not that it is there.
pub const STARTS: Duration = match cfg!(test) {
    true => Duration::from_millis(300),
    false => Duration::from_secs(8),
};
/// The same for a page, a folder or the browser.
pub const OPENS: Duration = match cfg!(test) {
    true => Duration::from_millis(200),
    false => Duration::from_secs(2),
};

/// All that one act may know: the PC, and what was so when it was asked.
pub struct Here {
    pub pc: Arc<dyn Pc>,
    /// What is installed, from the last scan.
    pub apps: Vec<Application>,
    /// The window in front as Ask began.
    pub front: Option<Seen>,
    pub stop: Stop,
    /// How long whoever asked waits for the outcome.
    pub time: Duration,
    /// Sable itself keeps the Windows taskbar away.
    pub hides_taskbar: bool,
    /// Apps the person has closed to Sable's eyes.
    pub excluded: Vec<String>,
    /// The window that was read last.
    pub viewed: Option<inside::Viewed>,
    /// What Sable has written into windows lately.
    pub wrote: Vec<inside::Wrote>,
    /// The player that Ask has used last, by its name.
    pub player: Option<String>,
    /// Apple's public search may be asked.
    pub lookup: bool,
    /// The person has not closed the windows of apps to Sable. Players are
    /// the ones that are worked without a model, so it is asked for them here.
    pub in_apps: bool,
    /// Of two things with one name, the one the person has chosen.
    pub nth: Option<usize>,
    /// Puts a line on the Notch while the act goes on.
    pub tell: Arc<dyn Fn(Line) + Send + Sync>,
    pub known: OnceCell<Apps>,
}

/// What a worker brings back to the window thread.
pub struct Worked {
    pub outcome: Outcome,
    /// How to take it back, where that can be done.
    pub back: Option<Way>,
    /// What the question of a `Confirm` is about.
    pub held: Option<Held>,
    /// The answers of a `Which` are values of this setting, and no settings.
    pub values: Option<(&'static Setting, Value)>,
    /// The app it was about, by the name this PC has for it.
    pub app: Option<String>,
    /// An app that has gone. It is looked for once more, a little later.
    pub ended: Option<Ended>,
    /// A setting of Sable's own does what was asked: the change, and what
    /// to say of it.
    pub own: Option<(serde_json::Value, String)>,
    /// A window that was read, for the steps in it.
    pub viewed: Option<inside::Viewed>,
    /// What stands in fields by Sable's hand now.
    pub wrote: Option<Vec<inside::Wrote>>,
    /// What had been done by the time it was stopped, in words.
    pub left: Option<String>,
    /// The person's own hand ended it. Only they start it again.
    pub touched: bool,
    /// The app itself asks the person something, in its own window.
    pub asks_there: bool,
    /// Words of it went to Apple's public search.
    pub apple: bool,
    /// What each answer of a `Which` does, where the answer alone does not
    /// say it. With the place of the one that is meant, among several of its
    /// name.
    pub picks: Vec<(Act, Option<usize>)>,
    // Of a way back alone.
    /// It is behind them, though it did not end as done: somebody changed it
    /// since, or it is gone.
    pub over: bool,
    /// The rest of the way, where only a part of it was gone.
    pub rest: Option<Way>,
    /// Changes that were not taken back, and still can be.
    pub still: Vec<Made>,
}
impl From<Outcome> for Worked {
    fn from(outcome: Outcome) -> Self {
        Self {
            outcome,
            back: None,
            held: None,
            values: None,
            app: None,
            ended: None,
            own: None,
            viewed: None,
            wrote: None,
            left: None,
            touched: false,
            asks_there: false,
            apple: false,
            picks: vec![],
            over: false,
            rest: None,
            still: vec![],
        }
    }
}
impl Worked {
    /// Whether nothing is left of a way back.
    pub fn is_over(&self) -> bool {
        self.over || matches!(self.outcome, Outcome::Done { .. } | Outcome::Already { .. })
    }
    pub fn of(mut self, app: &str) -> Self {
        self.app = Some(app.to_owned());
        self
    }
    pub fn with(mut self, back: Option<Way>) -> Self {
        self.back = back;
        self
    }
}
/// The outcome of an act that got no further, handed up at once.
pub type Not = Box<Worked>;
impl From<Outcome> for Not {
    fn from(outcome: Outcome) -> Self {
        Box::new(outcome.into())
    }
}

/// What waits for the person's yes. It is the exact target they were shown.
pub enum Held {
    Force(Forced),
    Setting(&'static Setting, Value),
    /// A change of the screen that goes back by itself.
    Keep(u64, String),
    /// Steps in a window, of which the first was asked about.
    Rest(inside::Rest),
    /// A field that goes back to what was in it, and all that is still to be
    /// taken back. The field is the first of it.
    Back(inside::Control, Vec<Made>),
    /// One song for one playlist, and whether they were told that not all of
    /// that list could be read.
    Music(Act, bool),
}
impl Held {
    /// Whether it leads into the window of an app.
    pub fn inside(&self) -> bool {
        matches!(self, Self::Rest(_) | Self::Back(..) | Self::Music(..))
    }
}
/// How to take one change back.
pub enum Way {
    Sound(Source, Change),
    Device(Moved),
    Headset(Headset),
    Player(Back),
    Tune(u64),
    /// Start an app again that was closed.
    Open(Application),
    /// Each window with what puts it back, and how it was left. One that had
    /// not followed yet was left no way in particular. With the name of their
    /// app, or none where they were all there are.
    Placed(Vec<(Window, Stood, Option<Stands>)>, String),
    /// A control inside a window.
    Control(inside::Control),
    /// The window of a player.
    Window(players::Undoing),
    /// A setting of Sable's own: before, and after.
    Own(serde_json::Value, serde_json::Value),
    /// A note, a reminder, an alarm or a timer that was made.
    Entry(u64),
    /// A timer that was stopped: its name, its length and what was left.
    Timer(String, u64, u64),
    /// Several, the last change first.
    All(Vec<Way>),
}
impl Way {
    /// Whether it leads into the window of an app.
    pub fn inside(&self) -> bool {
        match self {
            Self::Control(_) | Self::Window(_) => true,
            Self::All(ways) => ways.iter().any(Self::inside),
            _ => false,
        }
    }
}

impl Here {
    /// What the hands may read, and what stops them.
    pub fn terms(&self) -> Terms {
        voice::hands::terms(self.excluded.clone(), &self.stop)
    }
    /// Tells the person what comes next, before it is done.
    pub fn says(&self, line: &str, app: &str) {
        (self.tell)(Line {
            says: line.to_owned(),
            app: Some(app.to_owned()),
            at: At::Doing,
        })
    }
    /// The apps as they are now. Looked at once in an act, and only where it
    /// names one.
    pub fn known(&self) -> &Apps {
        self.known.get_or_init(|| {
            let mut apps = self.apps.clone();
            self.pc.windows(&mut apps);
            Apps::new(apps, &self.pc.programs())
        })
    }
    /// The one app of a name, or who is meant is asked.
    pub fn app(&self, said: &str, among: Among) -> Result<(String, &Application), Not> {
        let known = self.known();
        match known.find(said, among) {
            Found::One(name) => match apps::one(known.entries(), &name) {
                Ok(Some(app)) => Ok((name, app[0])),
                _ => Err(not(&format!("Couldn’t find an app named {said}")).into()),
            },
            Found::Several(answers) => Err(Outcome::Which {
                asks: format!("Which {said}?"),
                answers,
            }
            .into()),
            Found::None => Err(not(&format!("Couldn’t find an app named {said}")).into()),
        }
    }
    /// Waits until something is so. `Err` where the person stopped it.
    pub fn until(
        &self,
        limit: Duration,
        every: Duration,
        so: impl Fn() -> bool,
    ) -> Result<bool, Not> {
        let end = std::time::Instant::now() + limit;
        loop {
            if so() {
                return Ok(true);
            }
            if std::time::Instant::now() >= end {
                return Ok(false);
            }
            if self.stop.wait(every) {
                return Err(Outcome::Stopped.into());
            }
        }
    }
    fn leaving<'a>(&'a self, name: &'a str) -> Leaving<'a> {
        Leaving {
            apps: self.known().entries(),
            name,
            front: self.front.as_ref().map(Seen::identity),
            stop: &self.stop,
        }
    }
    /// The name an app is ended by, with the entry that starts it again.
    fn to_end(&self, app: &Option<String>) -> Result<(String, Option<Application>), Not> {
        let Some(said) = app else {
            let entry = self.front.as_ref().and_then(|w| {
                let mut all = self.known().entries().iter();
                all.find(|a| a.windows.contains(&w.window)).cloned()
            });
            return Ok(("this app".into(), entry));
        };
        match self.app(said, Among::Running) {
            Ok((name, entry)) => Ok((name, Some(entry.clone()))),
            Err(no) if matches!(no.outcome, Outcome::Which { .. }) => Err(no),
            // A program that no list has can still be running.
            Err(_) => Ok((said.clone(), None)),
        }
    }
}

/// Does one act, by its class. What has to be asked first gets no further
/// than to its question.
pub fn work(here: &Here, act: &Act) -> Worked {
    if here.stop.stopped() {
        return Outcome::Stopped.into();
    }
    let worked = match act.class() {
        Class::Never => Ok(not("Sable leaves that to you").into()),
        Class::Ask => ask(here, act),
        Class::AtOnce | Class::Undoable => carry_out(here, act),
    };
    worked.unwrap_or_else(|no| *no)
}

/// The question before an act that cannot be taken back. Changes nothing.
fn ask(here: &Here, act: &Act) -> Result<Worked, Not> {
    match act {
        Act::Quit { app, .. } => {
            let (name, _) = here.to_end(app)?;
            let (asks, forced) = here.pc.force(&here.leaving(&name))?;
            Ok(question(asks, "Force quit".into(), Held::Force(forced)))
        }
        Act::Power { kind } => {
            // A row that would do it without a question is no row for this.
            let Some(s) = power(*kind).filter(|s| s.risk == Risk::Ask) else {
                return Ok(later::yet("do that"));
            };
            setting(here, s, &Value::Do)
        }
        _ => Ok(later::yet("do that")),
    }
}
pub fn question(asks: String, yes: String, held: Held) -> Worked {
    let no = match held {
        Held::Keep(..) => "Revert",
        _ => "Cancel",
    };
    Worked {
        held: Some(held),
        ..Outcome::Confirm {
            asks,
            yes,
            no: no.into(),
            held: 0,
        }
        .into()
    }
}
/// The person said yes to exactly this.
pub fn agreed(here: &Here, held: Held) -> Worked {
    if here.stop.stopped() {
        return Worked {
            still: match held {
                Held::Back(_, rest) => rest,
                _ => vec![],
            },
            ..Outcome::Stopped.into()
        };
    }
    match held {
        Held::Force(forced) => {
            let (outcome, ended) = here.pc.end(forced);
            Worked {
                ended,
                ..outcome.into()
            }
        }
        Held::Setting(s, to) => told(s, &to, here.pc.change(s, &to, true, &here.stop)),
        Held::Keep(change, says) => match here.pc.keep(change) {
            true => Worked::from(done(says)).with(Some(Way::Tune(change))),
            false => not("It already reverted").into(),
        },
        Held::Rest(rest) => inside::go(here, rest),
        Held::Music(act, unread) => players::agreed(here, &act, unread),
        Held::Back(control, mut rest) => {
            let mut first = inside::control_back(here, &control);
            if let Some(Held::Back(_, all)) = &mut first.held {
                // It is not what they were asked about any more, and they are
                // asked again.
                *all = rest;
                return first;
            }
            let mut left = vec![];
            if !rest.is_empty() {
                let Made {
                    number,
                    request,
                    way,
                } = rest.remove(0);
                let made = |way| Made {
                    number,
                    request,
                    way,
                };
                if !first.is_over() {
                    left.push(made(Way::Control(control.unasked())))
                }
                if let Way::All(mut ways) = way {
                    ways.remove(0);
                    if !ways.is_empty() {
                        rest.insert(0, made(Way::All(ways)))
                    }
                }
            }
            let mut worked = all_back(here, vec![first.outcome], rest);
            match &mut worked.held {
                Some(Held::Back(_, rest)) => rest.extend(left),
                _ => worked.still.extend(left),
            }
            worked
        }
    }
}
/// The person said no, or nothing.
pub fn declined(here: &Here, held: Held) -> Worked {
    match held {
        Held::Keep(change, _) => {
            let worked = undone(here.pc.undo(change, &Stop::default()));
            // It is the way back that the person will ask for next.
            let back = (!worked.is_over()).then_some(Way::Tune(change));
            worked.with(back)
        }
        _ => Outcome::Stopped.into(),
    }
}

fn carry_out(here: &Here, act: &Act) -> Result<Worked, Not> {
    Ok(match act {
        Act::Open { app } => open(here, app)?,
        Act::Close { app } => leave(here, app, |leaving| here.pc.close(leaving))?,
        Act::Quit { app, .. } => leave(here, app, |leaving| here.pc.quit(leaving))?,
        Act::Place { app, to } => place(here, app.as_deref(), *to)?,
        Act::Find { app, text } => find(here, app.as_deref(), text)?,
        Act::Level { of, to } => sounds::level(here, of, *to)?,
        Act::Mute { of, on } => sounds::mute(here, of, *on)?,
        Act::Media { player, key } => sounds::media(here, player.as_deref(), *key)?,
        Act::Music { .. } => players::music(here, act)?,
        Act::Setting { name, to } => by_words(here, name, to)?,
        Act::Page { name } => page(here, name)?,
        Act::Power { kind } => match power(*kind) {
            Some(s) => setting(here, s, &Value::Do)?,
            None => later::yet("do that"),
        },
        Act::Link { to } => link(here, to)?,
        Act::Web { browser, what } => web::web(here, browser.as_deref(), what)?,
        Act::Photos { of } => here.pc.files(true, of, &here.stop).into(),
        Act::Songs { of } => here.pc.files(false, of, &here.stop).into(),
        Act::Look { app, find, .. } => inside::look(here, app, find.as_deref())?,
        Act::Work { view, steps } => inside::work(here, *view, steps),
        Act::Cannot { wish, page } => {
            let mut no = later::cannot(wish);
            let found = page.as_deref().map(tune::pages).unwrap_or_default();
            if let (Outcome::Not { offer, .. }, Some(page)) = (&mut no.outcome, found.first()) {
                *offer = Some(to_page(&page.name))
            }
            no
        }
        // These are Sable's own and never come to a worker.
        Act::Sable { .. }
        | Act::Note { .. }
        | Act::Remind { .. }
        | Act::Alarm { .. }
        | Act::Timer { .. }
        | Act::StopTimer
        | Act::Notebook
        | Act::Undo => later::yet("do that"),
    })
}

// ---- Apps and their windows ----

pub fn open(here: &Here, said: &str) -> Result<Worked, Not> {
    let (name, app) = here.app(said, Among::Installed)?;
    Ok(bring(here, app)?.of(&name))
}
/// Forward where it runs, and started where it does not.
pub fn bring(here: &Here, app: &Application) -> Result<Worked, Not> {
    let name = &app.name;
    if let Some(window) = app.windows.first() {
        here.pc.forward(*window);
        let there = here.until(FOLLOWS, LOOK, || {
            app.windows.contains(&here.pc.front().window)
        })?;
        // Windows decides who may come to the front.
        return Ok(match there {
            true => done(format!("Switched to {name}")),
            false => unseen(format!("{name} is open, but couldn’t come to the front")),
        }
        .into());
    }
    let before = here.pc.front();
    if !here.pc.start(app) {
        return Ok(not(&format!("Windows couldn’t open {name}")).into());
    }
    // A folder, a page of the Control Panel or a game of a launcher shows a
    // window that belongs to somebody else.
    if app.executable.is_empty() && app.aumid.is_empty() || app.source == "Folder" {
        let there = here.until(OPENS, LOOK, || here.pc.front() != before)?;
        return Ok(match there {
            true if app.source != "Steam" && app.source != "Epic" => {
                done(format!("{name} is open"))
            }
            _ => unseen(format!("Windows is opening {name}")),
        }
        .into());
    }
    let all = std::cell::RefCell::new(here.known().entries().to_vec());
    let there = here.until(STARTS, LOOK * 4, || {
        let mut all = all.borrow_mut();
        here.pc.windows(&mut all);
        all.iter().any(|a| a.id == app.id && !a.windows.is_empty())
    })?;
    Ok(match there {
        true => done(format!("{name} is open")),
        false => unseen(format!("Started {name}, but no window appeared yet")),
    }
    .into())
}
fn leave(
    here: &Here,
    app: &Option<String>,
    how: impl FnOnce(&Leaving) -> (Outcome, Option<Ended>),
) -> Result<Worked, Not> {
    let (name, entry) = here.to_end(app)?;
    let (outcome, ended) = how(&here.leaving(&name));
    Ok(Worked {
        // One that no list has could not be found again to start it.
        back: ended.as_ref().and(entry.clone()).map(Way::Open),
        app: entry.map(|a| a.name).or(app.clone()),
        ended,
        ..outcome.into()
    })
}
/// The windows of an app, or the one in front as Ask began, and what to call
/// it.
pub fn windows_of(here: &Here, app: Option<&str>) -> Result<(Vec<Window>, String), Not> {
    let Some(said) = app else {
        let front = here.front.as_ref().filter(|w| here.pc.same(w));
        let Some(w) = front else {
            return Err(not("Couldn’t tell which window you mean. Click it and try again").into());
        };
        return Ok((vec![w.window], "The window".into()));
    };
    let (name, _) = here.app(said, Among::Running)?;
    // In the order they lie on each other, the one on top first.
    let mut windows: Vec<Window> = vec![];
    for app in apps::one(here.known().entries(), &name)
        .ok()
        .flatten()
        .unwrap_or_default()
    {
        for window in &app.windows {
            if !windows.contains(window) {
                windows.push(*window)
            }
        }
    }
    if windows.is_empty() {
        return Err(not(&format!("{name} has no open window")).into());
    }
    Ok((windows, name))
}
fn place(here: &Here, app: Option<&str>, to: Place) -> Result<Worked, Not> {
    let is = match to {
        Place::Minimized => "is minimized",
        Place::Maximized => "is maximized",
        Place::Restored => "is restored",
        Place::Left => "is on the left half",
        Place::Right => "is on the right half",
        Place::NextScreen => "is on the next display",
        Place::OnTop => "stays on top",
        Place::NotOnTop => "no longer stays on top",
    };
    let (mut windows, name) = windows_of(here, app)?;
    if to != Place::Minimized {
        // Of several the one that is small is wanted back, and the one on top
        // is meant for the rest.
        let small = |w: &Window| here.pc.stands(*w).is_some_and(|s| s.0 == Shown::Small);
        let at = windows.iter().position(small);
        let at = at.filter(|_| to == Place::Restored).unwrap_or(0);
        windows = vec![windows[at]];
    }
    Ok(placed(here, windows, to, Some(name), is))
}
/// "Show the desktop": every window, and the one in front last, so that it
/// comes back on top of the others.
fn desktop(here: &Here) -> Worked {
    let mut windows: Vec<Window> = vec![];
    for window in here.known().entries().iter().flat_map(|a| &a.windows) {
        if !windows.contains(window) {
            windows.push(*window)
        }
    }
    if windows.is_empty() {
        return already("No windows are open").into();
    }
    let front = here.front.as_ref().map(|w| w.window);
    windows.sort_by_key(|w| front == Some(*w));
    placed(here, windows, Place::Minimized, None, "are minimized")
}
/// Without a name they are all there are.
fn placed(here: &Here, windows: Vec<Window>, to: Place, whose: Option<String>, is: &str) -> Worked {
    let all = whose.is_none();
    let name = whose.unwrap_or("All windows".into());
    let (mut back, mut followed, mut refused) = (vec![], true, None);
    let mut others = 0;
    for window in windows {
        if here.stop.stopped() {
            break;
        }
        let (stood, left) = match here.pc.place(window, to) {
            Ok(Put::Done(stood)) => (stood, here.pc.stands(window)),
            Ok(Put::Unseen(stood)) => {
                followed = false;
                (stood, None)
            }
            Ok(Put::Already) => continue,
            // It closed meanwhile, and is not there to be seen.
            Err(Why::Gone) if all => continue,
            Err(why) => {
                refused = Some(why);
                others += 1;
                continue;
            }
        };
        back.push((window, stood, left))
    }
    let outcome = match (back.is_empty(), refused) {
        _ if here.stop.stopped() => Outcome::Stopped,
        (false, Some(_)) if all && followed => done(format!("{name} except {others} {is}")),
        (_, Some(why)) => no(why),
        (true, None) if to == Place::NotOnTop => {
            already(&format!("{name} isn’t set to stay on top"))
        }
        (true, None) => already(&format!("{name} {is} already")),
        (false, _) if followed => done(format!("{name} {is}")),
        _ if all => unseen("Some windows haven’t changed yet".into()),
        _ => unseen(format!("Asked {name}, but it hasn’t changed yet")),
    };
    let whose = if all { String::new() } else { name.clone() };
    let back = (!back.is_empty()).then_some(Way::Placed(back, whose));
    let worked = Worked::from(outcome).with(back);
    // "It" is an app, and never all of them.
    if all {
        return worked;
    }
    worked.of(&name)
}
/// Why nothing was done, in the words of the hands.
pub fn no(why: Why) -> Outcome {
    match why {
        Why::Unarmed => not(OFF),
        why => not(why.says().trim_end_matches('.')),
    }
}
fn find(here: &Here, app: Option<&str>, text: &str) -> Result<Worked, Not> {
    let (windows, name) = windows_of(here, app)?;
    let front = here.front.as_ref().map(|w| w.window);
    let window = match windows.as_slice() {
        [one] => *one,
        many => match front.filter(|w| many.contains(w)) {
            Some(window) => window,
            None => {
                let says = format!("{name} has multiple windows open. Click one and try again");
                return Ok(not(&says).into());
            }
        },
    };
    // By its program alone it can be closed to Sable. The hands ask that
    // again, and what only the window itself can tell.
    let mut exes: Vec<String> = here
        .known()
        .entries()
        .iter()
        .filter(|a| a.windows.contains(&window))
        .map(apps::effective_exe_stem)
        .collect();
    let mine = here.front.as_ref().filter(|w| w.window == window);
    exes.extend(mine.map(|w| apps::exe_stem(&w.identity().process).to_owned()));
    let closed = exes
        .iter()
        .filter(|exe| !exe.is_empty())
        .find_map(|exe| hands::closed(exe, "", "", &here.excluded));
    if let Some(why) = closed {
        return Ok(no(why).into());
    }
    // Its Find box is a control as any other.
    if !here.in_apps {
        return Ok(players::barred("search", &name).into());
    }
    let worked: Worked = match here.pc.find_in(window, text, &here.terms()) {
        Ok(Came::Seen { .. } | Came::Already { .. }) => {
            done("Filled the app’s Find box".into()).into()
        }
        Ok(Came::Unseen { .. }) => {
            unseen("Wrote in the app’s Find box, but couldn’t confirm it".into()).into()
        }
        Ok(Came::Stopped { typed }) => {
            let all = hands::harmless(text).chars().count();
            let left = (typed > 0).then(|| inside::typed_of(typed, all, "the Find box"));
            match here.stop.stopped() {
                true => Worked {
                    left,
                    ..Outcome::Stopped.into()
                },
                false => inside::touched(
                    Act::Find {
                        app: app.map(str::to_owned),
                        text: text.to_owned(),
                    },
                    left.as_deref(),
                ),
            }
        }
        // What would have to be asked about is no box to search with.
        Ok(Came::Asks(_) | Came::Keys { .. }) => no(Why::NoBox).into(),
        Err(why) => no(why).into(),
    };
    Ok(match app {
        Some(_) => worked.of(&name),
        None => worked,
    })
}

// ---- Links, pages and folders ----

fn link(here: &Here, to: &str) -> Result<Worked, Not> {
    let (what, name) = match links::find(to) {
        Some(Link::Web(address)) => {
            // What stands behind the site can be what somebody searches for.
            let host = address.trim_start_matches("https://");
            let host = host.split(['/', '?', '#']).next().unwrap_or_default();
            let name = host.trim_start_matches("www.").to_owned();
            return web::page(here, None, &address, &name);
        }
        Some(Link::Folder(folder)) => {
            let (list, sub) = match folder {
                Folder::Downloads => ("Downloads", None),
                Folder::Documents => ("Documents", None),
                Folder::Pictures => ("Pictures", None),
                Folder::Music => ("Music", None),
                Folder::Videos => ("Videos", None),
                Folder::Desktop => ("Desktop", None),
                Folder::Screenshots => ("Pictures", Some("Screenshots")),
            };
            // Where the person has moved it to.
            let mut listed = here.apps.iter().filter(|a| a.source == "Folder");
            let at = listed
                .find(|a| a.name.eq_ignore_ascii_case(list))
                .map(|a| Path::new(&a.target).to_owned())
                .map(|at| sub.map_or(at.clone(), |sub| at.join(sub)));
            let name = sub.unwrap_or(list);
            match at {
                Some(at) => (at.to_string_lossy().into_owned(), name.to_owned()),
                None => return Ok(not(&format!("Couldn’t find the {name} folder")).into()),
            }
        }
        None => return Ok(not(&format!("Couldn’t find a site or folder named {to}")).into()),
    };
    let before = here.pc.front();
    if !here.pc.open(&what) {
        return Ok(not(&format!("Windows couldn’t open {name}")).into());
    }
    Ok(
        match here.until(OPENS, LOOK, || here.pc.front() != before)? {
            true => done(format!("{name} is open")),
            false => unseen(format!("Windows is opening {name}")),
        }
        .into(),
    )
}
/// A page of Windows' settings, to open it with one click.
pub fn to_page(name: &str) -> Offer {
    Offer {
        label: "Open page".into(),
        act: Box::new(Act::Page { name: name.into() }),
    }
}
fn page(here: &Here, said: &str) -> Result<Worked, Not> {
    let of_setting = |s: &&Setting| s.title.eq_ignore_ascii_case(said);
    let (name, address) = if said == "home" {
        ("Windows Settings".to_owned(), "ms-settings:".to_owned())
    } else if let Some(s) = tune::rows().iter().find(of_setting) {
        (s.title.to_owned(), s.page())
    } else {
        let mut found = tune::pages(said);
        match found.len() {
            0 => return Ok(not(&format!("No Windows Settings page named {said}")).into()),
            1 => {
                let page = found.remove(0);
                (page.name, page.uri)
            }
            _ => {
                return Ok(Outcome::Which {
                    asks: "Which page?".into(),
                    answers: found.into_iter().map(|p| p.name).collect(),
                }
                .into())
            }
        }
    };
    let before = here.pc.front();
    if !here.pc.page(&address) {
        return Ok(not("Couldn’t open Windows Settings").into());
    }
    Ok(
        match here.until(OPENS, LOOK, || here.pc.front() != before)? {
            true => done(format!("{name} is open")),
            false => unseen(format!("Windows is opening {name}")),
        }
        .into(),
    )
}

// ---- Settings ----

fn power(kind: Power) -> Option<&'static Setting> {
    tune::setting(match kind {
        Power::Lock => "lock",
        Power::ScreenOff => "screen_off",
        Power::Sleep => "sleep",
        Power::Restart => "restart",
        Power::ShutDown => "shut_down",
        Power::SignOut => "sign_out",
        Power::EmptyBin => "recycle_bin",
    })
}
fn by_words(here: &Here, name: &str, to: &str) -> Result<Worked, Not> {
    let Some(wish) = tune::resolve(name, to) else {
        let found = tune::find(name);
        if found.len() > 1 {
            return Ok(Outcome::Which {
                asks: "Which setting?".into(),
                answers: found.iter().map(|w| w.setting.title.into()).collect(),
            }
            .into());
        }
        let page = tune::pages(name);
        return Ok(Outcome::Not {
            says: format!("Couldn’t find a setting named {name}"),
            offer: page.first().map(|p| to_page(&p.name)),
        }
        .into());
    };
    let s = wish.setting;
    match wish.want {
        Want::Be(to) => setting(here, s, &to),
        Want::Read => Ok(match s.part() {
            Some(Part::Sound) => sounds::is(here, s)?,
            _ => told(s, &Value::Do, here.pc.setting(s)),
        }),
        Want::Unsaid if s.kind == Kind::Action => match asks::cut(to, 40) {
            to if to.is_empty() => setting(here, s, &Value::Do),
            // "Lock" and "never" is no order to lock.
            to => Ok(Outcome::Not {
                says: format!("“{to}” doesn’t work for {}", s.title),
                offer: Some(to_page(s.title)),
            }
            .into()),
        },
        Want::Unsaid if s.part() == Some(Part::Sound) => sounds::choose(here, s),
        Want::Unsaid => Ok(Outcome::Not {
            says: format!("Say what to set {} to", s.title),
            offer: Some(to_page(s.title)),
        }
        .into()),
    }
}
/// Makes a setting what was asked, or brings its question.
pub fn setting(here: &Here, s: &'static Setting, to: &Value) -> Result<Worked, Not> {
    match (s.id, to) {
        // Sable's own switch keeps the taskbar away. Windows' would do
        // nothing that anyone could see.
        ("taskbar_hide", Value::On(true)) if here.hides_taskbar => {
            return Ok(already("Sable keeps the Windows taskbar hidden").into())
        }
        ("taskbar_hide", Value::On(false) | Value::Flip) if here.hides_taskbar => {
            return Ok(Worked {
                own: Some((
                    serde_json::json!({ "hide_windows_taskbar": false }),
                    "The Windows taskbar is back".into(),
                )),
                ..done(String::new()).into()
            })
        }
        ("bluetooth_connect", Value::Name(name)) => return sounds::connect(here, s, name),
        _ => {}
    }
    match s.part() {
        Some(Part::Sound) => sounds::row(here, s, to),
        Some(Part::Dictation) => Ok(later::yet("start dictation for you")),
        Some(Part::Windows) => Ok(desktop(here)),
        None => Ok(told(s, to, here.pc.change(s, to, false, &here.stop))),
    }
}
/// What the table of settings read back, as an outcome.
pub fn told(s: &'static Setting, to: &Value, came: tune::Outcome) -> Worked {
    use tune::Outcome as Came;
    match came {
        Came::Already { says } => Outcome::Already { says }.into(),
        // It goes back by itself unless the person can still see and say so.
        Came::Changed {
            says,
            change: Some(change),
            returns: Some(_),
        } => question(
            format!("{says} Keep it?"),
            "Keep".into(),
            Held::Keep(change, says),
        ),
        Came::Changed { says, change, .. } => Worked::from(done(says)).with(change.map(Way::Tune)),
        Came::Opened { says } => done(says).into(),
        Came::Ask { asks, yes } => question(asks, yes, Held::Setting(s, to.clone())),
        Came::Page { says, page, opened } => Outcome::Not {
            says,
            offer: page.filter(|_| !opened).map(|_| to_page(s.title)),
        }
        .into(),
        Came::Not { says } | Came::Over { says } => not(&says).into(),
        Came::Which { asks, answers } => Worked {
            values: Some((s, to.clone())),
            ..Outcome::Which { asks, answers }.into()
        },
        // Nobody can tell what it is now, so the way back matters most here.
        Came::Unseen { says, change } => Worked::from(unseen(says)).with(change.map(Way::Tune)),
        Came::Read { says } => Outcome::Read { text: says }.into(),
        Came::Elsewhere(_) => later::yet("do that"),
        Came::Stopped => Outcome::Stopped.into(),
    }
}
fn undone(came: tune::Outcome) -> Worked {
    use tune::Outcome as Came;
    let over = |says: &str| Worked {
        over: true,
        ..not(says).into()
    };
    match came {
        Came::Already { says } | Came::Changed { says, .. } | Came::Opened { says } => {
            done(says).into()
        }
        Came::Not { says } | Came::Page { says, .. } => not(&says).into(),
        Came::Unseen { says, .. } => unseen(says).into(),
        Came::Stopped => Outcome::Stopped.into(),
        Came::Over { says } => over(&says),
        Came::Ask { .. } | Came::Which { .. } | Came::Read { .. } | Came::Elsewhere(_) => {
            over("That can’t be undone")
        }
    }
}

// ---- The way back ----

/// Takes a change back, and only while it is still what Sable made it. What
/// could not be taken back is the `rest`, for another try.
fn take_back(here: &Here, way: Way) -> Worked {
    if here.stop.stopped() {
        return Worked {
            rest: Some(way),
            ..Outcome::Stopped.into()
        };
    }
    let way = match way {
        Way::All(ways) => return each_back(here, ways),
        way => way,
    };
    let mut worked = match &way {
        Way::Sound(source, change) => sounds::sound_back(here, source, change),
        Way::Device(moved) => sounds::device_back(here, moved),
        Way::Headset(set) => sounds::let_go(here, set),
        Way::Player(back) => sounds::player_back(here, back),
        Way::Tune(change) => undone(here.pc.undo(*change, &here.stop)),
        Way::Open(app) => {
            // Its windows were those of before.
            let app = Application {
                windows: vec![],
                ..app.clone()
            };
            let worked = bring(here, &app).unwrap_or_else(|no| *no);
            Worked {
                // Started once is enough, seen or not.
                over: !matches!(worked.outcome, Outcome::Not { .. }),
                ..worked
            }
        }
        Way::Placed(windows, name) => placed_back(here, windows, name),
        Way::Control(control) => inside::control_back(here, control),
        Way::Window(undoing) => players::back(here, undoing),
        // Sable's own is taken back on the thread that holds it, and several
        // have gone their way above.
        Way::Own(..) | Way::Entry(_) | Way::Timer(..) | Way::All(_) => not(OFF).into(),
    };
    if worked.rest.is_none() && !worked.is_over() {
        worked.rest = Some(way)
    }
    worked
}
/// The parts of one change, up to one that is asked about first. That one is
/// the first of the `rest` then.
fn each_back(here: &Here, ways: Vec<Way>) -> Worked {
    let (mut all, mut left) = (vec![], vec![]);
    let mut ways = ways.into_iter();
    while let Some(way) = ways.next() {
        let mut worked = take_back(here, way);
        let rest = worked.rest.take();
        if worked.held.is_some() {
            let rest = rest.into_iter().chain(ways).chain(left);
            worked.rest = Some(Way::All(rest.collect()));
            return worked;
        }
        all.push(worked.outcome);
        left.extend(rest)
    }
    Worked {
        over: left.is_empty(),
        rest: (!left.is_empty()).then_some(Way::All(left)),
        ..together(all).into()
    }
}
/// One change after another, up to one that is asked about first. The others
/// wait for the answer with it.
pub fn all_back(here: &Here, mut all: Vec<Outcome>, changes: Vec<Made>) -> Worked {
    let mut still = vec![];
    let mut changes = changes.into_iter();
    while let Some(Made {
        number,
        request,
        way,
    }) = changes.next()
    {
        let mut worked = take_back(here, way);
        let left = worked.rest.take().map(|way| Made {
            number,
            request,
            way,
        });
        if let Some(Held::Back(_, rest)) = &mut worked.held {
            rest.extend(left);
            rest.extend(changes);
            rest.extend(still);
            return worked;
        }
        all.push(worked.outcome);
        still.extend(left)
    }
    Worked {
        still,
        ..together(all).into()
    }
}
fn placed_back(here: &Here, windows: &[(Window, Stood, Option<Stands>)], name: &str) -> Worked {
    // Where one was moved by hand since, the person has them as they want.
    let still = |(window, _, left): &(Window, Stood, Option<Stands>)| {
        left.is_none_or(|left| {
            let now = here.pc.stands(*window);
            now.is_none_or(|now| now.still(&left))
        })
    };
    // Of all of them the others still come back.
    let all = name.is_empty();
    if !all && !windows.iter().all(still) {
        return theirs(name);
    }
    let (mut refused, mut left) = (None, vec![]);
    for (window, stood, was) in windows.iter().filter(|w| still(w)) {
        if here.stop.stopped() {
            left.push((*window, *stood, *was));
            continue;
        }
        match here.pc.put_back(stood) {
            Ok(Put::Done(_) | Put::Already) => {}
            // On its way, so it stands nowhere in particular.
            Ok(Put::Unseen(_)) => left.push((*window, *stood, None)),
            Err(Why::Gone) if all => {}
            Err(why) => {
                refused = Some(why);
                if why != Why::Gone {
                    left.push((*window, *stood, *was))
                }
            }
        }
    }
    let outcome = match refused {
        _ if here.stop.stopped() => Outcome::Stopped,
        Some(why) => no(why),
        None if left.is_empty() && all => done("Restored the windows".into()),
        None if left.is_empty() => done(format!("Restored {name}")),
        None if all => unseen("Some windows haven’t changed yet".into()),
        None => unseen(format!("Asked {name}, but it hasn’t changed yet")),
    };
    Worked {
        over: left.is_empty(),
        rest: (!left.is_empty()).then(|| Way::Placed(left, name.into())),
        ..outcome.into()
    }
}
/// Somebody changed it since, and what they made of it stays.
pub fn theirs(what: &str) -> Worked {
    Worked {
        over: true,
        ..not(&format!(
            "{what} changed since then, so Sable left it alone"
        ))
        .into()
    }
}
/// Several outcomes as one: the worst of them, with all that was said.
pub fn together(mut all: Vec<Outcome>) -> Outcome {
    if all.len() < 2 {
        return all.pop().unwrap_or_else(|| not("Nothing to undo"));
    }
    let mut says = vec![];
    let (mut worst, mut stopped) = (0, false);
    for outcome in all {
        let (weight, said) = match outcome {
            Outcome::Done { says, .. } | Outcome::Already { says } => (0, says),
            Outcome::Unseen { says } => (1, says),
            Outcome::Not { says, .. } => (2, says),
            Outcome::Stopped => {
                stopped = true;
                continue;
            }
            _ => continue,
        };
        worst = worst.max(weight);
        says.push(said.trim_end_matches('.').to_owned())
    }
    if says.is_empty() && stopped {
        return Outcome::Stopped;
    }
    let says = says.join(". ");
    match worst {
        0 => done(says),
        1 => unseen(says),
        _ => not(&says),
    }
}
