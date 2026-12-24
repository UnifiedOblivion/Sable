//! Inside a window: its controls are read, and then worked one at a time, up
//! to the first that is not as it was. A control is known by its name and its
//! kind, which is what the person sees. Its number is only good for the list
//! it stood in, and a list grows old while somebody thinks about a question.
//! What they said yes to is another matter: that is the one control they were
//! asked about, and no other of its name.
use super::{
    asks::{self, Letter},
    done, not,
    pc::Window,
    unseen,
    work::*,
};
use platform_win::hands::{
    self, harmless, Asked, Change, Found, Item, Kind, Risk, Terms, Why, Work, Worked as Came,
};
use std::time::Instant;
use voice::acts::{self, Act, Listed, Offer, Outcome, Step};

/// The window that was last read, and what was in it.
#[derive(Clone)]
pub struct Viewed {
    window: Window,
    app: String,
    id: u32,
    /// What it was called then. Words that are written there are for whoever
    /// the talk was with.
    title: String,
    items: Vec<Item>,
}
/// What is still to be done there after a question.
pub struct Rest {
    view: Viewed,
    steps: Vec<Step>,
    /// What the first of them was asked with, and so all a yes is good for.
    asked: Option<(Asked, Vec<Letter>)>,
    /// What had been done by the time they were asked, in words.
    pub before: Option<String>,
}
/// Words Sable has put into a field. They stand in the question before they
/// are sent, also where that is asked for later.
#[derive(Clone, Debug, PartialEq)]
pub struct Wrote {
    window: Window,
    field: String,
    kind: Kind,
    text: String,
    pub at: Instant,
    /// Something was sent from that window since. An empty field says then
    /// that it was this.
    sent: bool,
}
/// A control as it was left, and what makes it as it was.
#[derive(Clone)]
pub struct Control {
    window: Window,
    kind: Kind,
    name: String,
    back: Work,
    /// What the window was called.
    title: String,
    /// What the person was asked before it goes back.
    asked: Option<Asked>,
}
impl Control {
    /// The same, for another day: whoever answered was asked about today.
    pub fn unasked(self) -> Self {
        Self {
            asked: None,
            ..self
        }
    }
}
#[cfg(test)]
impl Control {
    /// A field with other words in it than before.
    pub fn sample(window: Window, kind: Kind, name: &str, was: &str) -> Self {
        Self {
            window,
            kind,
            name: name.into(),
            back: Work::Write(was.into()),
            title: "@Anna - Discord".into(),
            asked: None,
        }
    }
}
/// What has been done in a window so far.
#[derive(Default)]
struct Did {
    /// Of the last step, and of every step that did something.
    says: String,
    all: Vec<String>,
    ways: Vec<Option<Way>>,
    wrote: Vec<Wrote>,
    /// A field that was not filled to the end.
    begun: Option<String>,
}
impl Did {
    /// What is behind it where it did not get to the end.
    fn so_far(&self) -> Option<String> {
        match self.all.as_slice() {
            [] => None,
            [one] => Some(one.clone()),
            all => Some(format!("{} steps completed", all.len())),
        }
    }
    /// The same before what ended it.
    fn then(&self, says: String) -> String {
        match self.so_far() {
            Some(before) => format!("{before}. {says}"),
            None => says,
        }
    }
    /// So much of a text is in a field now.
    fn note(&mut self, window: Window, item: &Item, text: &str) {
        self.wrote
            .retain(|w| (w.window, w.kind) != (window, item.kind) || w.field != item.name);
        let text = harmless(text);
        if !text.is_empty() && item.kind != Kind::Slider {
            self.wrote.push(Wrote {
                window,
                field: item.name.clone(),
                kind: item.kind,
                text,
                at: Instant::now(),
                sent: false,
            })
        }
    }
}

fn named(name: &str) -> String {
    match name.trim() {
        "" => "That control".into(),
        name => format!("“{name}”"),
    }
}
fn as_hands(work: &acts::Work) -> Work {
    match work {
        acts::Work::Press => Work::Press,
        acts::Work::Switch(on) => Work::Switch(*on),
        acts::Work::Write(text) => Work::Write(text.clone()),
        acts::Work::Choose => Work::Choose,
        acts::Work::Open => Work::Open,
        acts::Work::Reveal => Work::Reveal,
    }
}

pub fn look(here: &Here, said: &str, find: Option<&str>) -> Result<Worked, Not> {
    let (windows, name) = windows_of(here, Some(said)).map_err(|mut no| {
        // It has to be there before it can be read.
        if let Outcome::Not { offer, .. } = &mut no.outcome {
            *offer = Some(Offer {
                label: "Open".into(),
                act: Box::new(Act::Open { app: said.into() }),
            })
        }
        no
    })?;
    let front = here.front.as_ref().map(|w| w.window);
    let window = front.filter(|w| windows.contains(w)).unwrap_or(windows[0]);
    let terms = here.terms();
    let mut view = here.pc.look(window, find, &terms);
    if view == Err(Why::Asleep) {
        // Windows has put it to sleep, and it can be read once it is open.
        open(here, said)?;
        view = here.pc.look(window, find, &terms)
    }
    if here.stop.stopped() {
        return Err(Outcome::Stopped.into());
    }
    let view = view.map_err(no)?;
    if view.items.is_empty() {
        return Ok(not(&format!("Sable can’t read any controls in {name}")).into());
    }
    let mut text = format!("List {}\n", view.id);
    if find.is_some() && !view.matched {
        text += "No control has that name. The window has these:\n"
    }
    text += &view.text();
    // With its title and the addresses, which are not for the model.
    let links = view
        .items
        .iter()
        .filter_map(|i| Some((i.n, i.leads.clone()?)));
    let listed = Listed {
        text,
        window: asks::window(&view.title, &name, asks::TITLE),
        links: links.collect(),
    };
    let mut worked = Worked::from(Outcome::Listed(listed)).of(&name);
    worked.viewed = Some(Viewed {
        window,
        app: name,
        id: view.id,
        title: view.title,
        items: view.items,
    });
    Ok(worked)
}

pub fn work(here: &Here, view: u32, steps: &[Step]) -> Worked {
    match here.viewed.clone().filter(|v| v.id == view) {
        Some(view) => {
            let steps = steps.to_vec();
            let rest = Rest {
                view,
                steps,
                asked: None,
                before: None,
            };
            go(here, rest)
        }
        None => no(Why::Old).into(),
    }
}
/// Works one control of a list that was read just now.
pub fn use_one(
    here: &Here,
    window: Window,
    app: &str,
    view: hands::View,
    on: u16,
    work: acts::Work,
) -> Worked {
    let view = Viewed {
        window,
        app: app.to_owned(),
        id: view.id,
        title: view.title,
        items: view.items,
    };
    let rest = Rest {
        view,
        steps: vec![Step {
            on,
            work,
            then: None,
        }],
        asked: None,
        before: None,
    };
    go(here, rest)
}
/// The steps in their order. A yes is for the first of them alone.
pub fn go(here: &Here, rest: Rest) -> Worked {
    let mut did = Did {
        wrote: here.wrote.clone(),
        ..Default::default()
    };
    let ended = steps(here, &rest, &mut did);
    let mut worked = ended.unwrap_or_else(|| match did.ways.is_empty() {
        true => Outcome::Already {
            says: did.says.clone(),
        }
        .into(),
        false => done(did.says.clone()).into(),
    });
    if worked.outcome == Outcome::Stopped {
        let left: Vec<String> = did.so_far().into_iter().chain(did.begun.take()).collect();
        worked.left = (!left.is_empty()).then(|| left.join(". "))
    }
    did.ways.reverse();
    // Only where every step has a way back is there one for all of them.
    let ways: Option<Vec<Way>> = did.ways.into_iter().collect();
    worked.back = ways.filter(|w| !w.is_empty()).map(Way::All);
    worked.wrote = Some(did.wrote);
    worked.of(&rest.view.app)
}
/// What ended them early, if anything did.
fn steps(here: &Here, rest: &Rest, did: &mut Did) -> Option<Worked> {
    let Rest {
        view, steps, asked, ..
    } = rest;
    let mut asked = asked.as_ref();
    let mut view = view.clone();
    if let Some((asked, _)) = asked {
        // They have read what it is called by now.
        view.title = asked.window.clone()
    }
    for (i, step) in steps.iter().enumerate() {
        if here.stop.stopped() {
            return Some(Outcome::Stopped.into());
        }
        let Some(item) = view.items.iter().find(|item| item.n == step.on) else {
            return Some(not(&did.then(said(Why::Changed))).into());
        };
        let left = |asked, before| Rest {
            view: view.clone(),
            steps: steps[i..].to_vec(),
            asked,
            before,
        };
        // What is in the fields by now is a part of what they said yes to.
        let yes = asked
            .take()
            .filter(|(asked, letters)| *letters == letters_for(here, &view, &did.wrote, asked));
        let yes = yes.map(|(asked, _)| asked);
        here.pc.works(view.window);
        let came = one(here, &view, item, &step.work, yes);
        if let (acts::Work::Write(text), Ok(came)) = (&step.work, &came) {
            match came {
                Came::Stopped { typed: 0 } | Came::Asks(_) | Came::Keys { .. } => {}
                Came::Stopped { typed } => did.note(
                    view.window,
                    item,
                    &text.chars().take(*typed).collect::<String>(),
                ),
                _ => did.note(view.window, item, text),
            }
        }
        let used = matches!(came, Ok(Came::Seen { .. } | Came::Unseen { .. }));
        if used && yes.is_some_and(|y| y.risk == Risk::Acts) {
            let there = did.wrote.iter_mut().filter(|w| w.window == view.window);
            there.for_each(|w| w.sent = true)
        }
        let writes = matches!(step.work, acts::Work::Write(_));
        let turned = matches!(came, Ok(Came::Seen { .. })) && !writes;
        match came {
            Ok(Came::Seen { name, change, back }) => {
                did.says = told(&name, &change, &view.app);
                did.all.push(did.says.clone());
                did.ways.push(back.map(|back| {
                    // Play is called Pause now.
                    let name = match change {
                        Change::Named(now) => now,
                        _ => name,
                    };
                    Way::Control(Control {
                        window: view.window,
                        kind: item.kind,
                        name,
                        back,
                        title: view.title.clone(),
                        asked: None,
                    })
                }))
            }
            Ok(Came::Already { name }) if did.ways.is_empty() => {
                did.says = format!("{} is already set", named(&name))
            }
            Ok(Came::Already { .. }) => {}
            Ok(Came::Unseen { name }) => {
                let says = did.then(tried(&name, &step.work));
                did.ways.push(None);
                return Some(unseen(says).into());
            }
            Ok(Came::Asks(now)) => {
                let letters = letters_for(here, &view, &did.wrote, &now);
                let (asks, yes) = asks::ask(&now, &view.app, &letters);
                let before = match (&rest.before, did.so_far()) {
                    (Some(before), Some(now)) => Some(format!("{before}. {now}")),
                    (before, now) => now.or_else(|| before.clone()),
                };
                let rest = left(Some((*now, letters)), before);
                return Some(question(asks, yes, Held::Rest(rest)));
            }
            // Typed into already, or it could not be.
            Ok(Came::Keys { .. }) => return Some(not(&did.then(said(Why::NoWay))).into()),
            Ok(Came::Stopped { typed }) => {
                did.begun = begun(typed, item, &step.work);
                if typed > 0 {
                    // What stands in the field stays there.
                    did.ways.push(None)
                }
                return Some(match here.stop.stopped() {
                    true => Outcome::Stopped.into(),
                    false => {
                        let act = Act::Work {
                            view: view.id,
                            steps: steps[i..].to_vec(),
                        };
                        touched(act, did.begun.as_deref())
                    }
                });
            }
            Err(why) => return Some(refused(why, did)),
        }
        if let Some(next) = &step.then {
            match here.pc.appears(view.window, next, &here.terms()) {
                Ok(true) => {}
                _ if here.stop.stopped() => return Some(Outcome::Stopped.into()),
                Ok(false) => {
                    let says = did.then(format!("{} didn’t appear", named(next)));
                    return Some(unseen(says).into());
                }
                Err(why) => return Some(refused(why, did)),
            }
        }
        if turned && i + 1 < steps.len() {
            // "Open the talk with Anna and write": it is called that because
            // of this very step, and not behind anybody's back.
            view.title = here.pc.title(view.window)
        }
    }
    None
}
fn said(why: Why) -> String {
    why.says().trim_end_matches('.').to_owned()
}
fn refused(why: Why, did: &Did) -> Worked {
    match no(why) {
        Outcome::Not { says, .. } => not(&did.then(says)).into(),
        other => other.into(),
    }
}
/// Used once, and nothing was seen of it.
fn tried(name: &str, work: &acts::Work) -> String {
    match work {
        acts::Work::Write(_) => format!("Wrote in {}, but couldn’t confirm it", named(name)),
        _ => format!("Tried {}, but nothing changed yet", named(name)),
    }
}
/// What stands in a field that was not filled to the end.
fn begun(typed: usize, item: &Item, work: &acts::Work) -> Option<String> {
    let all = match work {
        acts::Work::Write(text) => harmless(text).chars().count(),
        _ => 0,
    };
    (typed > 0).then(|| {
        let field = named(&item.name);
        typed_of(typed, all, &field)
    })
}
pub fn typed_of(typed: usize, all: usize, field: &str) -> String {
    let are = if typed == 1 { "is" } else { "are" };
    format!("{typed} of {all} characters {are} in {field}")
}
/// What is in the fields Sable has written into, for whoever is to send it.
/// Words that go into a field of their own, and a switch of Windows, send
/// nothing.
fn letters_for(here: &Here, view: &Viewed, wrote: &[Wrote], asked: &Asked) -> Vec<Letter> {
    let sends = match asked.risk {
        Risk::Replaces | Risk::Moved => false,
        Risk::Setting => matches!(asked.work, Work::Press | Work::Choose),
        Risk::Acts | Risk::Unnamed => true,
    };
    let window = view.window;
    let there: Vec<&Wrote> = wrote
        .iter()
        .filter(|w| sends && w.window == window)
        .collect();
    if there.is_empty() {
        return vec![];
    }
    let fields: Vec<(String, Kind)> = there.iter().map(|w| (w.field.clone(), w.kind)).collect();
    let now = here.pc.holds(window, &fields, &here.terms());
    let now = now.unwrap_or_else(|_| vec![None; fields.len()]);
    there
        .iter()
        .zip(now)
        .filter(|(w, now)| !w.sent || now.as_ref().is_some_and(|now| !now.is_empty()))
        .map(|(w, now)| Letter {
            field: w.field.clone(),
            wrote: w.text.clone(),
            now,
        })
        .collect()
}
fn one(
    here: &Here,
    view: &Viewed,
    item: &Item,
    work: &acts::Work,
    yes: Option<&Asked>,
) -> Result<Came, Why> {
    let terms = terms_in(here, &view.title);
    let how = as_hands(work);
    let mut came = here.pc.work(view.id, item.n, &how, yes, &terms);
    // Nobody was asked yet, so the one control of that name is still it.
    if yes.is_none() && matches!(came, Err(Why::Old | Why::Changed)) {
        let (id, n) = again(here, view.window, &item.name, item.kind)?;
        came = here.pc.work(id, n, &how, None, &terms)
    }
    let (acts::Work::Write(text), Ok(Came::Keys { view, on, .. })) = (work, &came) else {
        return came;
    };
    here.pc
        .type_in(*view, *on, text, yes, &terms)
        .map(|came| match came {
            // Keys can put other words there, and cannot empty a field.
            Came::Seen {
                name,
                change,
                back: Some(Work::Write(old)),
            } if old.is_empty() => Came::Seen {
                name,
                change,
                back: None,
            },
            came => came,
        })
}
/// For a window that was called this: words are asked about again where it is
/// another one by now.
fn terms_in(here: &Here, title: &str) -> Terms {
    Terms {
        window: Some(title.to_owned()),
        ..here.terms()
    }
}
/// The one control of exactly this name and kind, in a list of now.
fn again(here: &Here, window: Window, name: &str, kind: Kind) -> Result<(u32, u16), Why> {
    // One without a name could be any other by now.
    if name.trim().is_empty() {
        return Err(Why::Changed);
    }
    let Found::One(view) = here.pc.find(window, name, kind, &here.terms())? else {
        return Err(Why::Changed);
    };
    let same = view.items.iter().find(|i| i.name == name && i.kind == kind);
    same.map(|i| (view.id, i.n)).ok_or(Why::Changed)
}
fn told(name: &str, change: &Change, app: &str) -> String {
    let name = named(name);
    match change {
        Change::State { after, .. } if !after.is_empty() => format!("{name} is {after}"),
        Change::Named(now) => format!("{name} is now {}", named(now)),
        _ => format!("Used {name} in {app}"),
    }
}
/// The person took the keyboard. Only they start it again, and what was
/// begun is told as it is.
pub fn touched(act: Act, begun: Option<&str>) -> Worked {
    let begun = begun.map_or(String::new(), |b| format!("{b}. "));
    Worked {
        touched: true,
        ..Outcome::Not {
            says: format!("You took over, so Sable stopped. {begun}Say “go on” to continue"),
            offer: Some(Offer {
                label: "Go on".into(),
                act: Box::new(act),
            }),
        }
        .into()
    }
}
/// Makes a control what it was. In a field there may be words of the person's
/// own by now, so that is asked first.
pub fn control_back(here: &Here, control: &Control) -> Worked {
    let Control {
        window,
        kind,
        name,
        back,
        title,
        asked,
    } = control;
    let yes = asked.as_ref();
    here.pc.works(*window);
    let terms = terms_in(here, title);
    let at = match yes {
        // The hands know it by more than its name.
        Some(_) => Ok((0, 0)),
        None => again(here, *window, name, *kind),
    };
    let came = at.and_then(
        |(id, n)| match (here.pc.work(id, n, back, yes, &terms), back) {
            (Ok(Came::Keys { view, on, .. }), Work::Write(text)) => {
                here.pc.type_in(view, on, text, yes, &terms)
            }
            (came, _) => came,
        },
    );
    let name = named(name);
    match came {
        Ok(Came::Seen { .. } | Came::Already { .. }) => done(format!("Restored {name}")).into(),
        Ok(Came::Stopped { typed }) => Worked {
            left: (typed > 0).then(|| match typed {
                1 => format!("1 character is in {name}"),
                n => format!("{n} characters are in {name}"),
            }),
            ..Outcome::Stopped.into()
        },
        Ok(Came::Unseen { .. }) => Worked {
            // Pressed twice it could be on again.
            over: *back == Work::Press,
            ..unseen(format!("Tried {name}, but nothing changed yet")).into()
        },
        Ok(Came::Asks(asked)) => {
            // What is there now goes, and what comes in its place is said.
            let (asks, _) = asks::ask(&asked, "", &[]);
            let control = Control {
                asked: Some(*asked),
                ..control.clone()
            };
            question(asks, "Restore".into(), Held::Back(control, vec![]))
        }
        Ok(Came::Keys { .. }) => Worked {
            over: true,
            ..not("That can’t be undone").into()
        },
        Err(why) => Worked {
            over: why == Why::Gone,
            ..no(why).into()
        },
    }
}
