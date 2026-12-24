//! For a person at their own PC: what no stand-in can show, with their apps.
use super::*;
use voice::{
    acts::Listed,
    understand::{understand, Context},
};

/// Only what can be put back or opened again. Nothing that asks gets a yes.
fn let_through(act: &Act) -> bool {
    match act {
        Act::Open { .. }
        | Act::Level { .. }
        | Act::Mute { .. }
        | Act::Media { .. }
        | Act::Undo
        | Act::Close { app: Some(_) }
        | Act::Place { app: Some(_), .. }
        | Act::Quit {
            app: Some(_),
            force: false,
        } => true,
        Act::Setting { name, .. } => {
            let row = tune::setting(name);
            row.is_some_and(|s| s.risk == tune::Risk::Free && !s.returns)
        }
        _ => false,
    }
}
fn tell(what: &str, outcome: &Outcome, began: Instant) {
    let ms = began.elapsed().as_millis();
    let (how, says) = match outcome {
        Outcome::Done { says, undo } => (["done", "done, can go back"][undo.iter().count()], says),
        Outcome::Already { says } => ("so before", says),
        Outcome::Unseen { says } => ("not seen", says),
        Outcome::Not { says, .. } => ("not", says),
        Outcome::Which { asks, .. } | Outcome::Confirm { asks, .. } => ("asks", asks),
        Outcome::Read { .. } | Outcome::Listed(_) => ("read", &String::new()),
        Outcome::Stopped => ("stopped", &String::new()),
    };
    println!("“{what}”: {how}: {says} ({ms} ms)");
}
/// Sentences come in `SABLE_SESSION`, divided by `|`. A number between them
/// waits that many seconds. They go through the reader and the acts as in
/// Ask, and each prints what Sable saw. "Inside Discord: Mute" reads that
/// window, works the control of that name and takes it back. An empty one
/// counts how many installed apps open by their full name, and changes
/// nothing.
#[test]
#[ignore = "works the apps of this PC, by hand and with SABLE_SESSION"]
fn owner_session() {
    let Ok(session) = std::env::var("SABLE_SESSION") else {
        return;
    };
    let _com = events::Apartment::enter();
    let mut app = App::new(false).unwrap();
    app.bar.inventory = discovery::discover();
    app.bar.prefs.desktop_actions = true;
    app.bar.prefs.ask_acts = true;
    if session.trim().is_empty() {
        let began = Instant::now();
        let apps = app.apps_now();
        let made = began.elapsed();
        let mut names: Vec<_> = app.bar.inventory.apps.iter().map(|a| &a.name).collect();
        names.sort();
        names.dedup();
        let (mut found, mut times) = ([0; 3], vec![]);
        for name in &names {
            use voice::apps::{Among, Found};
            let began = Instant::now();
            let at = match apps.find(name, Among::Installed) {
                Found::None => 0,
                Found::One(_) => 1,
                Found::Several(_) => 2,
            };
            times.push(began.elapsed());
            found[at] += 1
        }
        times.sort();
        let [none, one, several] = found;
        println!(
            "{} names: {one} open, {several} are several apps, {none} are refused",
            names.len()
        );
        println!(
            "names of this PC made ready in {made:?}, one found within {:?}, the longest {:?}",
            times[times.len() / 2],
            times[times.len() - 1]
        );
        return;
    }
    hardware::arm();
    app.bar.writable = true;
    for said in session.split('|').map(str::trim) {
        if let Ok(seconds) = said.parse() {
            std::thread::sleep(Duration::from_secs(seconds));
            continue;
        }
        if let Some((name, control)) = said
            .strip_prefix("Inside ")
            .and_then(|said| said.split_once(": "))
        {
            inside(&mut app, name, control);
            continue;
        }
        let began = Instant::now();
        app.ask_opens();
        let last = app.acts.last();
        let apps = app.apps_now();
        let context = Context {
            apps: &apps,
            prefs: &app.bar.prefs.clone(),
            front: None,
            last: last.as_ref(),
        };
        let Some(acts) = understand(said, &context) else {
            println!("“{said}”: left to the model");
            continue;
        };
        if !acts.iter().all(let_through) {
            println!("“{said}”: known, and not done here");
            continue;
        }
        for act in acts {
            let outcome = one(&mut app, |app, to| app.act(act, Stop::default(), to));
            tell(said, &outcome, began);
        }
        for quit in std::mem::take(&mut app.quits) {
            if let Some(Some(again)) = quit.join() {
                println!("  3 s later: {again}")
            }
        }
    }
    app.bar.writable = false;
}
fn inside(app: &mut App, name: &str, control: &str) {
    let began = Instant::now();
    let look = Act::Look {
        app: name.into(),
        find: Some(control.into()),
        picture: false,
    };
    let read = ask(app, &[look]).remove(0);
    let what = format!("{control} in {name}");
    let Outcome::Listed(Listed { text, .. }) = &read else {
        return tell(&what, &read, began);
    };
    println!("“{what}”: {} lines ({} ms)", text.lines().count(), {
        began.elapsed().as_millis()
    });
    let number = |line: &str| line.split(' ').next()?.parse::<u16>().ok();
    let is = |line: &&str| line.contains(&format!("\"{control}\""));
    let view = text.lines().next().and_then(|l| l.strip_prefix("List "));
    let view = view.and_then(|n| n.parse().ok());
    let on = text.lines().filter(is).find_map(number);
    let (Some(view), Some(on)) = (view, on) else {
        return println!("“{what}”: no control of exactly that name");
    };
    let press = Act::Work {
        view,
        steps: vec![Step {
            on,
            work: Work::Press,
            then: None,
        }],
    };
    for act in [press, Act::Undo] {
        let began = Instant::now();
        let outcome = ask(app, &[act]).remove(0);
        tell(&what, &outcome, began);
        std::thread::sleep(Duration::from_secs(2))
    }
}
