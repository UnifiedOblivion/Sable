//! What Sable does inside a window, and where it puts one.
use super::*;
use crate::acts::inside as within;
use voice::understand::{understand, Context};

fn look(find: Option<&str>) -> Act {
    Act::Look {
        app: "Discord".into(),
        find: find.map(str::to_owned),
        picture: false,
    }
}
fn steps(view: u32, steps: &[(u16, Work)]) -> Act {
    let step = |(on, work): &(u16, Work)| Step {
        on: *on,
        work: work.clone(),
        then: None,
    };
    Act::Work {
        view,
        steps: steps.iter().map(step).collect(),
    }
}
fn write(text: &str) -> Work {
    Work::Write(text.into())
}
fn answer(app: &mut App, came: &Outcome, yes: bool) -> Outcome {
    let Outcome::Confirm { held, .. } = came else {
        panic!("{came:?} is no question")
    };
    let held = *held;
    one(app, |app, to| app.held(held, yes, Stop::default(), to))
}
fn asks(came: &Outcome) -> &str {
    match came {
        Outcome::Confirm { asks, .. } => asks,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_control_is_worked_by_the_list_that_was_read() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    // Before anything was read there is no list to work by.
    let mute = |list| steps(list, &[(1, Work::Switch(true))]);
    let came = ask(&mut app, &[mute(1)]).remove(0);
    assert!(matches!(came, Outcome::Not { .. }), "{came:?}");

    let came = ask(&mut app, &[look(None), mute(1)]);
    let text = says(&came[0]);
    assert!(
        text.starts_with("List 1\n1 switch \"Mute\" off\n"),
        "{text}"
    );
    assert_eq!(says(&came[1]), "“Mute” is on");
    assert_eq!(stand.log(), ["Switch(true) Mute"]);
    assert_eq!(stand.room().line, 1, "the person sees where Sable works");
    // The number of another list is nothing to go by.
    let came = ask(&mut app, &[mute(9)]).remove(0);
    assert!(matches!(came, Outcome::Not { .. }), "{came:?}");
    // The same again was so before.
    let came = ask(&mut app, &[mute(1)]).remove(0);
    assert!(matches!(came, Outcome::Already { .. }), "{came:?}");
    assert!(stand.log().is_empty());

    // A word that no control has: what the window has is told with that.
    let came = ask(&mut app, &[look(Some("Karaoke"))]).remove(0);
    assert!(says(&came).contains("No control has that name"), "{came:?}");
    app.bar.writable = false;
}
/// The list has grown old, by a question or because something else was read.
/// The control is found again by its name and kind, or nothing is pressed.
#[test]
fn an_old_list_never_leads_to_another_control() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    ask(&mut app, &[look(None)]);
    stand.room().list += 1;
    // What had the number 5 has another by now.
    for item in &mut stand.room().controls {
        item.n = 6 - item.n
    }
    let came = ask(&mut app, &[steps(1, &[(5, Work::Press)])]).remove(0);
    assert!(is_done(&came), "{came:?}");
    assert_eq!(stand.log(), ["Press Emoji"]);
    ask(&mut app, &[look(Some("Emoji"))]);
    let list = stand.room().list;
    stand.room().list += 1;
    stand.room().controls.retain(|i| i.name != "Emoji");
    let came = ask(&mut app, &[steps(list, &[(1, Work::Press)])]).remove(0);
    assert!(matches!(came, Outcome::Not { .. }), "{came:?}");
    assert!(stand.log().is_empty());
    app.bar.writable = false;
}
/// Law: what others notice is asked with the control by its name. One yes is
/// one press, and what comes after it asks for itself.
#[test]
fn one_yes_is_for_one_control() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    let act = |list| {
        let all = [(2, write("on my way")), (3, Work::Press), (4, Work::Press)];
        steps(list, &all)
    };
    let came = ask(&mut app, &[look(None), act(1)]).remove(1);
    assert_eq!(asks(&came), "Press “Send” in Discord?");
    assert_eq!(stand.log(), ["type \"on my way\" into Message"]);
    let next = answer(&mut app, &came, true);
    assert_eq!(asks(&next), "Press “Delete” in Discord?");
    assert_eq!(stand.log(), ["Press Send"]);
    // The first yes again does nothing, and a no leaves it as it is.
    let came = answer(&mut app, &came, true);
    assert!(matches!(came, Outcome::Not { .. }), "{came:?}");
    assert_eq!(answer(&mut app, &next, false), Outcome::Stopped);
    assert!(stand.log().is_empty());
    app.bar.writable = false;
}
/// Law: the first touch ends it. Whatever the run tries after that is
/// refused, until the person says so.
#[test]
fn after_a_touch_only_the_person_goes_on() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    stand.room().touch = true;
    let act = steps(1, &[(2, write("hello")), (5, Work::Press)]);
    let came = ask(&mut app, &[look(None), act.clone(), act.clone()]);
    let Outcome::Not {
        offer: Some(offer), ..
    } = &came[1]
    else {
        panic!("{came:?}")
    };
    assert_eq!(*offer.act, act, "all that was left");
    assert_eq!(came[2], not(YOURS));
    assert!(stand.log().is_empty());
    // "Go on" is that act, and nothing else is.
    ask(&mut app, &[]);
    let last = app.acts.last();
    let apps = app.apps_now();
    let cx = Context {
        apps: &apps,
        prefs: &app.bar.prefs.clone(),
        front: None,
        last: last.as_ref(),
    };
    let said = understand("Go on", &cx).unwrap();
    assert_eq!(said, [act]);
    let came = ask(&mut app, &said).remove(0);
    assert!(is_done(&came), "{came:?}");
    assert_eq!(stand.log(), ["type \"hello\" into Message", "Press Emoji"]);
    // With nothing left over it says nothing.
    let last = app.acts.last();
    let cx = Context {
        last: last.as_ref(),
        ..cx
    };
    assert_eq!(understand("go on", &cx), None);
    app.bar.writable = false;
}
#[test]
fn what_was_worked_goes_back_where_all_of_it_can() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    let undo = |app: &mut App| ask(app, &[Act::Undo]).remove(0);
    let on = (1, Work::Switch(true));
    let came = ask(&mut app, &[look(None), steps(1, std::slice::from_ref(&on))]).remove(1);
    assert!(
        matches!(came, Outcome::Done { undo: Some(_), .. }),
        "{came:?}"
    );
    assert!(is_done(&undo(&mut app)));
    assert_eq!(stand.log(), ["Switch(true) Mute", "Switch(false) Mute"]);
    // One of two cannot go back, and half of it is not offered.
    let list = stand.room().list;
    ask(&mut app, &[look(None)]);
    let both = steps(list + 1, &[on, (5, Work::Press)]);
    let came = ask(&mut app, &[both]).remove(0);
    assert!(matches!(came, Outcome::Done { undo: None, .. }), "{came:?}");
    stand.log();
    assert!(says(&undo(&mut app)).starts_with("That can’t"));
    assert!(stand.log().is_empty());

    // In a field may stand more by now than Sable wrote.
    let here = |field: Care| {
        stand.room().controls[1].care = field;
        inside_of(&stand)
    };
    let field = within::Control::sample((1, 7), Kind::Field, "Message", "old words");
    let worked = within::control_back(&here(Care::Ask(Risk::Replaces)), &field, false);
    assert_eq!(
        asks(&worked.outcome),
        "Restore “Message” to its previous value?"
    );
    assert!(stand.log().is_empty());
    let Some(held) = worked.held else {
        panic!("nothing is held for it")
    };
    let came = work::agreed(&here(Care::Ask(Risk::Replaces)), held);
    assert!(is_done(&came.outcome), "{:?}", came.outcome);
    assert_eq!(stand.log(), ["type \"old words\" into Message"]);
    app.bar.writable = false;
}
fn inside_of(stand: &Stand) -> Here {
    Here {
        pc: Arc::new(stand.clone()),
        apps: stand.room().apps.clone(),
        front: None,
        stop: Stop::default(),
        hides_taskbar: false,
        excluded: vec![],
        viewed: None,
        known: OnceCell::new(),
    }
}
/// An app that Windows has put to sleep is opened, as reading it was asked.
/// One without a window is offered to be.
#[test]
fn a_window_is_there_before_it_is_read() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    stand.room().asleep = true;
    let came = ask(&mut app, &[look(None)]).remove(0);
    assert!(matches!(came, Outcome::Read { .. }), "{came:?}");
    assert_eq!(stand.log(), ["forward 1"]);
    let steam = Act::Look {
        app: "Steam".into(),
        find: None,
        picture: false,
    };
    let came = ask(&mut app, &[steam]).remove(0);
    let Outcome::Not {
        offer: Some(offer), ..
    } = came
    else {
        panic!("{came:?}")
    };
    let open = Act::Open {
        app: "Steam".into(),
    };
    assert_eq!(*offer.act, open);
    assert!(stand.log().is_empty());
    app.bar.writable = false;
}
/// Law: what the person moved since is theirs.
#[test]
fn a_window_that_was_moved_since_stays_there() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    let left = Act::Place {
        app: name("Discord"),
        to: Place::Left,
    };
    for (by, goes) in [(3, true), (60, false)] {
        let came = ask(&mut app, std::slice::from_ref(&left)).remove(0);
        assert_eq!(says(&came), "Discord is on the left half");
        stand.room().stands[0].1 .1[0] += by;
        stand.log();
        let came = ask(&mut app, &[Act::Undo]).remove(0);
        assert_eq!(is_done(&came), goes, "{by}: {came:?}");
        assert_eq!(stand.log().len(), usize::from(goes));
    }
    let next = Act::Place {
        app: name("Discord"),
        to: Place::NextScreen,
    };
    let came = ask(&mut app, &[next]).remove(0);
    assert_eq!(came, not("There’s only one display"));
    app.bar.writable = false;
}
/// What the person chooses on the Notch comes back here, with no run that
/// waits for it.
#[test]
fn the_buttons_of_the_notch_reach_the_acts() {
    use crate::steps::Chosen;
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    app.screens[app.notch_at].connected = true;
    app.island_state(State::Rest);
    app.screens[app.notch_at].notch_surface_mut().shown = true;
    let settle = |app: &mut App| {
        let end = Instant::now() + Duration::from_secs(10);
        while !app.acts.under_way.is_empty() {
            app.finish_acts();
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(1))
        }
    };
    let words = |app: &App| app.deed_steps().words();

    // The offer of something that did not work.
    app.chosen(Chosen::Offer(louder(10)));
    settle(&mut app);
    assert_eq!(stand.log(), ["sound pc By(10)"]);
    assert_eq!(app.deed_steps().mark(), island::steps::At::Seen);
    let number = app.acts.changes.last().unwrap().number;
    app.chosen(Chosen::Undo(Undo(number)));
    settle(&mut app);
    assert_eq!(stand.log(), ["sound back"]);

    // One that has to be asked, and one that fits two.
    app.chosen(Chosen::Offer(quit("Discord", true)));
    settle(&mut app);
    assert!(app.deed_steps().asks(), "{}", words(&app));
    assert!(stand.log().is_empty());
    app.deed_answer(Some(1));
    settle(&mut app);
    assert_eq!(stand.log(), ["end Discord"]);
    let sublime = Act::Open {
        app: "Sublime".into(),
    };
    app.chosen(Chosen::Offer(sublime));
    settle(&mut app);
    assert!(app.deed_steps().asks(), "{}", words(&app));
    app.deed_answer(Some(1));
    settle(&mut app);
    assert_eq!(stand.log(), ["start Sublime Merge"]);

    // The stop ends it where it is.
    stand.room().stuck = true;
    let steam = Act::Open {
        app: "Steam".into(),
    };
    app.chosen(Chosen::Offer(steam));
    app.chosen(Chosen::Stop);
    settle(&mut app);
    assert!(!app.deed_steps().asks());
    assert_ne!(app.deed_steps().mark(), island::steps::At::Seen);

    // Where nobody can see the question, nothing is done.
    stand.room().stuck = false;
    stand.log();
    app.screens[app.notch_at].connected = false;
    app.chosen(Chosen::Offer(quit("Discord", true)));
    settle(&mut app);
    assert!(stand.log().is_empty());
    assert!(app.acts.held.is_none());
    app.bar.writable = false;
}
