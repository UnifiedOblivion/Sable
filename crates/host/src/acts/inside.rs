//! Inside a window: its controls are read, and then worked one at a time, up
//! to the first that is not as it was. A control is known by its name and its
//! kind, which is what the person sees. Its number is only good for the list
//! it stood in, and a list grows old while somebody thinks about a question.
use super::{done, not, pc::Window, unseen, work::*};
use platform_win::hands::{Change, Found, Item, Kind, Risk, Why, Work, Worked as Came};
use voice::acts::{self, Act, Offer, Outcome, Step};

/// The window that was last read, and what was in it.
#[derive(Clone)]
pub struct Viewed {
    window: Window,
    app: String,
    id: u32,
    items: Vec<Item>,
}
/// What is still to be done there after a question.
pub struct Rest {
    view: Viewed,
    steps: Vec<Step>,
}
/// A control as it was left, and what makes it as it was.
#[derive(Clone)]
pub struct Control {
    window: Window,
    kind: Kind,
    name: String,
    back: Work,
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
        }
    }
}
/// What has been done in a window so far.
#[derive(Default)]
struct Did {
    says: String,
    ways: Vec<Option<Way>>,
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
                label: "Open it".into(),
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
        return Ok(not(&format!("{name} shows nothing that Sable can read")).into());
    }
    let mut text = format!("List {}\n", view.id);
    if find.is_some() && !view.matched {
        text += "No control has that name. The window has these:\n"
    }
    text += &view.text();
    let mut worked = Worked::from(Outcome::Read { text }).of(&name);
    worked.viewed = Some(Viewed {
        window,
        app: name,
        id: view.id,
        items: view.items,
    });
    Ok(worked)
}

pub fn work(here: &Here, view: u32, steps: &[Step]) -> Worked {
    match here.viewed.clone().filter(|v| v.id == view) {
        Some(view) => {
            let steps = steps.to_vec();
            go(here, Rest { view, steps }, false)
        }
        None => no(Why::Old).into(),
    }
}
/// The steps in their order. The yes is for the first of them alone.
pub fn go(here: &Here, rest: Rest, yes: bool) -> Worked {
    let mut did = Did::default();
    let ended = steps(here, &rest, yes, &mut did);
    let mut worked = ended.unwrap_or_else(|| match did.ways.is_empty() {
        true => Outcome::Already { says: did.says }.into(),
        false => done(did.says).into(),
    });
    did.ways.reverse();
    // Only where every step has a way back is there one for all of them.
    let ways: Option<Vec<Way>> = did.ways.into_iter().collect();
    worked.back = ways.filter(|w| !w.is_empty()).map(Way::All);
    worked.of(&rest.view.app)
}
/// What ended them early, if anything did.
fn steps(here: &Here, rest: &Rest, mut yes: bool, did: &mut Did) -> Option<Worked> {
    let Rest { view, steps } = rest;
    for (i, step) in steps.iter().enumerate() {
        if here.stop.stopped() {
            return Some(Outcome::Stopped.into());
        }
        let Some(item) = view.items.iter().find(|item| item.n == step.on) else {
            return Some(no(Why::Changed).into());
        };
        let left = |from: usize| Rest {
            view: view.clone(),
            steps: steps[from..].to_vec(),
        };
        here.pc.works(view.window);
        match one(here, view, item, &step.work, yes) {
            Ok(Came::Seen { name, change, back }) => {
                did.says = told(&name, &change, &view.app);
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
                    })
                }))
            }
            Ok(Came::Already { name }) if did.ways.is_empty() => {
                did.says = format!("{} was so already", named(&name))
            }
            Ok(Came::Already { .. }) => {}
            Ok(Came::Unseen { name }) => {
                did.ways.push(None);
                let says = format!("{} was used, and nothing changed yet", named(&name));
                return Some(unseen(says).into());
            }
            Ok(Came::Asks { name, risk, .. }) => {
                let (asks, yes) = question_of(&name, risk, &step.work, &view.app);
                return Some(question(asks, yes, Held::Rest(left(i))));
            }
            // Typed into already, or it could not be.
            Ok(Came::Keys { .. }) => return Some(no(Why::NoWay).into()),
            Ok(Came::Stopped { typed }) => {
                if typed > 0 {
                    // What stands in the field stays there.
                    did.ways.push(None)
                }
                return Some(match here.stop.stopped() {
                    true => Outcome::Stopped.into(),
                    false => touched(left(i)),
                });
            }
            Err(why) => return Some(no(why).into()),
        }
        yes = false;
        if let Some(next) = &step.then {
            match here.pc.appears(view.window, next, &here.terms()) {
                Ok(true) => {}
                _ if here.stop.stopped() => return Some(Outcome::Stopped.into()),
                Ok(false) => return Some(unseen(format!("{} did not appear", named(next))).into()),
                Err(why) => return Some(no(why).into()),
            }
        }
    }
    None
}
fn one(here: &Here, view: &Viewed, item: &Item, work: &acts::Work, yes: bool) -> Result<Came, Why> {
    let terms = here.terms();
    let how = as_hands(work);
    let (mut id, mut n) = (view.id, item.n);
    let mut came = here.pc.work(id, n, &how, yes, &terms);
    if matches!(came, Err(Why::Old | Why::Changed)) {
        (id, n) = again(here, view.window, &item.name, item.kind)?;
        came = here.pc.work(id, n, &how, yes, &terms)
    }
    let acts::Work::Write(text) = work else {
        return came;
    };
    if !matches!(came, Ok(Came::Keys { .. })) {
        return came;
    }
    here.pc
        .type_in(id, n, text, yes, &terms)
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
fn question_of(name: &str, risk: Risk, work: &acts::Work, app: &str) -> (String, String) {
    if risk == Risk::Replaces {
        let asks = format!("Replace what is in {} in {app}?", named(name));
        return (asks, "Replace".into());
    }
    let verb = match work {
        acts::Work::Press => "Press",
        acts::Work::Switch(_) => "Switch",
        acts::Work::Write(_) => "Write in",
        acts::Work::Choose => "Choose",
        acts::Work::Open => "Open",
        acts::Work::Reveal => "Show",
    };
    let what = match risk {
        Risk::Unnamed => "a control without a name".to_owned(),
        _ => named(name),
    };
    let yes = verb.trim_end_matches(" in").to_owned();
    (format!("{verb} {what} in {app}?"), yes)
}
/// The person took the keyboard. Only they start it again, and what was
/// begun is told as it is.
fn touched(rest: Rest) -> Worked {
    let act = Act::Work {
        view: rest.view.id,
        steps: rest.steps,
    };
    Worked {
        touched: true,
        ..Outcome::Not {
            says: "You took the keyboard, so Sable stopped. Say “go on” for the rest".into(),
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
pub fn control_back(here: &Here, control: &Control, yes: bool) -> Worked {
    let Control {
        window,
        kind,
        name,
        back,
    } = control;
    here.pc.works(*window);
    let terms = here.terms();
    let came = again(here, *window, name, *kind).and_then(|(id, n)| {
        match (here.pc.work(id, n, back, yes, &terms), back) {
            (Ok(Came::Keys { .. }), Work::Write(text)) => here.pc.type_in(id, n, text, yes, &terms),
            (came, _) => came,
        }
    });
    let name = named(name);
    match came {
        Ok(Came::Seen { .. } | Came::Already { .. }) => done(format!("{name} is as it was")).into(),
        Ok(Came::Stopped { .. }) => Outcome::Stopped.into(),
        Ok(Came::Unseen { .. }) => Worked {
            // Pressed twice it could be on again.
            over: *back == Work::Press,
            ..unseen(format!("{name} was used, and nothing changed yet")).into()
        },
        Ok(Came::Asks { .. }) => {
            let asks = format!("Put {name} back to what it was?");
            let held = Held::Back(control.clone(), vec![]);
            question(asks, "Put it back".into(), held)
        }
        Ok(Came::Keys { .. }) => Worked {
            over: true,
            ..not("That can’t be taken back").into()
        },
        Err(why) => Worked {
            over: why == Why::Gone,
            ..no(why).into()
        },
    }
}
