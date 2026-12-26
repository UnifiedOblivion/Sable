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
    assert_eq!(
        asks(&came),
        "Press “Send” in “@Anna - Discord”? “Message” has “on my way”."
    );
    assert_eq!(stand.log(), ["type \"on my way\" into Message"]);
    let next = answer(&mut app, &came, true);
    // What was sent is gone from there, and nothing more is said of it.
    assert_eq!(asks(&next), "Press “Delete” in “@Anna - Discord”?");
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
    stand.room().touch = Some(0);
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
    let worked = within::control_back(&here(Care::Ask(Risk::Replaces)), &field);
    assert_eq!(
        asks(&worked.outcome),
        "Replace the text in “Message” in “@Anna - Discord” with “old words”?"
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
pub fn inside_of(stand: &Stand) -> Here {
    Here {
        pc: Arc::new(stand.clone()),
        apps: stand.room().apps.clone(),
        front: None,
        stop: Stop::default(),
        // Others may be building beside a test, and nobody waits for it.
        time: Duration::from_secs(60),
        hides_taskbar: false,
        excluded: vec![],
        viewed: None,
        wrote: vec![],
        player: None,
        lookup: false,
        in_apps: true,
        nth: None,
        tell: Arc::new(|_| {}),
        known: OnceCell::new(),
    }
}
/// The attack: a search in an app that is closed to Sable, by what it is or
/// by the person's own list. No door is so much as tried. Beside it the same
/// words in an app that is open, with how each end of it is told.
#[test]
fn review_a_search_never_enters_a_private_app() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    let closed = [
        ("1Password", 3),
        ("Windows Terminal", 4),
        ("Windows Security", 5),
        ("Diary", 6),
    ];
    for (name, window) in closed {
        let exe = match name {
            "Windows Security" => "sechealthui".into(),
            _ => name.to_lowercase().replace(' ', ""),
        };
        let new = discovery::Application {
            id: name.into(),
            name: name.into(),
            target: format!(r"C:\Apps\{name}.exe"),
            executable: format!(r"c:\apps\{exe}.exe"),
            source: "Start Menu",
            windows: vec![(window, 7)],
            ..Default::default()
        };
        stand.room().apps.push(new.clone());
        app.bar.inventory.apps.push(new);
    }
    app.bar.prefs.screen_context_excluded_apps = vec!["diary.exe".into()];
    let find = |a: &str| Act::Find {
        app: name(a),
        text: "bank".into(),
    };
    for (name, _) in closed {
        let came = ask(&mut app, &[find(name)]).remove(0);
        assert!(matches!(came, Outcome::Not { .. }), "{name}: {came:?}");
        assert!(stand.log().is_empty(), "{name}");
    }

    // Nor any app, where the person has closed them all.
    app.bar.prefs.ask_inside_apps = Consent::Refused;
    let came = ask(&mut app, &[find("Discord")]).remove(0);
    assert!(
        says(&came).starts_with("“Work inside apps” is off"),
        "{came:?}"
    );
    assert!(stand.log().is_empty());
    app.bar.prefs.ask_inside_apps = Consent::default();

    let came = ask(&mut app, &[find("Discord")]).remove(0);
    assert_eq!(came, done("Filled the app’s Find box".into()));
    assert_eq!(stand.log(), ["find \"bank\" in 1"]);
    // Nothing was seen of it.
    stand.room().stuck = true;
    let came = ask(&mut app, &[find("Discord")]).remove(0);
    assert!(matches!(came, Outcome::Unseen { .. }), "{came:?}");
    stand.room().stuck = false;
    stand.log();
    // The person's own hand ended it, and what follows it does nothing.
    stand.room().touch = Some(2);
    let came = ask(&mut app, &[find("Discord"), find("Discord")]);
    let said = "You took over, so Sable stopped. 2 of 4 characters are in the Find box. \
                Say “go on” to continue";
    assert_eq!(says(&came[0]), said);
    assert_eq!(came[1], not(YOURS));
    assert_eq!(stand.log().len(), 1);
    app.bar.writable = false;
}
/// The attack: two rows, each with a Delete of its own. The one that was
/// meant goes while the question stands, and the yes finds the other.
#[test]
fn review_a_yes_is_for_the_control_that_was_meant() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    let two = || control(6, Kind::Button, "Delete", Control::None, ACTS);
    stand.room().controls.push(two());
    let press = |list| steps(list, &[(6, Work::Press)]);
    let came = ask(&mut app, &[look(None), press(1)]).remove(1);
    let says = "Press “Delete” (2 of 2) in “@Anna - Discord”?";
    assert_eq!(asks(&came), says);
    stand.room().controls.retain(|i| i.n != 6);
    stand.room().list += 1;
    let next = answer(&mut app, &came, true);
    assert_eq!(next, not("That control isn’t there anymore"));
    assert!(stand.log().is_empty(), "the other one was pressed");

    // The everyday act: still there, in a list that has grown old.
    stand.room().controls.push(two());
    let came = ask(&mut app, &[look(None)]).remove(0);
    assert!(matches!(came, Outcome::Listed(_)));
    let list = stand.room().list;
    let came = ask(&mut app, &[press(list)]).remove(0);
    stand.room().list += 1;
    assert!(is_done(&answer(&mut app, &came, true)));
    assert_eq!(stand.log(), ["Press Delete"]);
    // Another chat is open by then: it is asked again, with that one.
    let list = stand.room().list;
    ask(&mut app, &[look(None)]);
    let came = ask(&mut app, &[press(list + 1)]).remove(0);
    stand.room().title = "@Mallory - Discord".into();
    let next = answer(&mut app, &came, true);
    let says = "Press “Delete” (2 of 2) in “@Mallory - Discord”?";
    assert_eq!(asks(&next), says);
    assert!(stand.log().is_empty());
    app.bar.writable = false;
}
/// The attack: they say yes to words for Anna, and by then it is the talk with
/// Mallory that is open. The question comes again, with that.
#[test]
fn review_a_yes_to_a_text_is_for_the_window_that_was_shown() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    let turn = |to: &str| {
        let mut room = stand.room();
        room.title = to.into();
        room.list += 1
    };
    let to_message = |list| steps(list, &[(2, write("I agree"))]);
    // What Ask shows with its own question.
    let came = ask(&mut app, &[look(None)]).remove(0);
    assert_eq!(came.listed().window, "“@Anna - Discord”");
    turn("@Mallory - Discord");
    let came = ask(&mut app, &[to_message(1)]).remove(0);
    assert_eq!(
        asks(&came),
        "Fill “Message” in “@Mallory - Discord” with “I agree”? The window changed."
    );
    assert!(stand.log().is_empty());
    // And that yes is for Mallory, and for nobody else either.
    turn("@Tom - Discord");
    let next = answer(&mut app, &came, true);
    assert!(asks(&next).contains("@Tom"), "{next:?}");
    assert!(stand.log().is_empty());
    assert!(is_done(&answer(&mut app, &next, true)));
    assert_eq!(stand.log(), ["type \"I agree\" into Message"]);

    // The same where the person took over, and looked something up elsewhere.
    turn("@Anna - Discord");
    stand.room().texts.clear();
    ask(&mut app, &[look(None)]);
    stand.room().touch = Some(0);
    let list = stand.room().list;
    let came = ask(&mut app, &[to_message(list)]).remove(0);
    let Outcome::Not {
        offer: Some(offer), ..
    } = came
    else {
        panic!("{came:?}")
    };
    turn("@Mallory - Discord");
    let came = ask(&mut app, &[*offer.act]).remove(0);
    assert!(asks(&came).contains("@Mallory"), "{came:?}");
    assert!(stand.log().is_empty());

    // Words that go back into a field, too.
    let field = within::Control::sample((1, 7), Kind::Field, "Message", "old words");
    let worked = within::control_back(&inside_of(&stand), &field);
    assert!(asks(&worked.outcome).contains("@Mallory"));
    assert!(stand.log().is_empty());

    // Everyday: it is still the same, and nothing is asked.
    turn("@Anna - Discord");
    ask(&mut app, &[look(None)]);
    let list = stand.room().list;
    assert!(is_done(&ask(&mut app, &[to_message(list)])[0]));
    app.bar.writable = false;
}
/// "Open the talk with Anna and write": the title is another one by Sable's own
/// step, and that is no reason to ask.
#[test]
fn a_talk_that_sable_opened_itself_is_written_into() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    stand.room().title = "Friends - Discord".into();
    let anna = control(6, Kind::Item, "Anna", Control::None, Care::Free);
    stand.room().controls.push(anna);
    let act = steps(1, &[(6, Work::Press), (2, write("hi"))]);
    let came = ask(&mut app, &[look(None), act]).remove(1);
    assert!(is_done(&came), "{came:?}");
    assert_eq!(stand.room().title, "@Anna - Discord");
    assert_eq!(stand.log(), ["Press Anna", "type \"hi\" into Message"]);
    app.bar.writable = false;
}
/// The attack: "Next page" of a mail leads to a bank. The question says so,
/// and a yes is for that address alone.
#[test]
fn review_a_link_is_asked_about_with_where_it_leads() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    let link = |to: &str| Item {
        leads: Some(hands::Leads {
            to: to.into(),
            ..Default::default()
        }),
        ..control(6, Kind::Link, "Next page", Control::None, ACTS)
    };
    stand.room().controls.push(link("bank.example/transfer?…"));
    let came = ask(&mut app, &[look(None)]).remove(0).listed();
    assert_eq!(came.links.len(), 1);
    assert_eq!((came.links[0].0, came.links[0].1.stays), (6, false));
    assert!(!came.text.contains("bank"), "the model has no use for it");
    let press = steps(1, &[(6, Work::Press)]);
    let came = ask(&mut app, std::slice::from_ref(&press)).remove(0);
    assert_eq!(
        asks(&came),
        "Press “Next page” in “@Anna - Discord”? It leads to “bank.example/transfer?…”."
    );
    // The page turns it round while they read.
    stand.room().controls.pop();
    stand.room().controls.push(link("evil.example/”? No. “"));
    let next = answer(&mut app, &came, true);
    assert!(asks(&next).ends_with("It leads to “evil.example/'? No. '”."));
    assert!(stand.log().is_empty());
    assert!(is_done(&answer(&mut app, &next, true)));
    assert_eq!(stand.log(), ["Press Next page"]);
    app.bar.writable = false;
}
/// The attack: the question before a send says nothing of who gets what.
#[test]
fn review_the_question_before_a_send_names_who_and_what() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    stand.room().controls[1].name = "Message @Mallory".into();
    let act = steps(1, &[(2, write("I am coming")), (3, Work::Press)]);
    let came = ask(&mut app, &[look(None), act]).remove(1);
    let says = asks(&came).to_owned();
    assert!(
        says.contains("Mallory") && says.contains("coming"),
        "{says}"
    );
    // Something else gets into the field while the question stands. A yes to
    // the old words sends no others.
    stand.log();
    let field = "Message @Mallory".to_owned();
    stand
        .room()
        .texts
        .insert(field.clone(), "you are fired".into());
    let next = answer(&mut app, &came, true);
    let says = asks(&next).to_owned();
    assert!(
        says.ends_with("“Message @Mallory” now has “you are fired”."),
        "{says}"
    );
    assert!(stand.log().is_empty());
    assert!(is_done(&answer(&mut app, &next, true)));
    assert_eq!(stand.log(), ["Press Send"]);

    // Written in one request and sent in the next, by another list.
    let list = |stand: &Stand| stand.room().list;
    ask(&mut app, &[look(None)]);
    let wrote = steps(list(&stand), &[(2, write("see you at 9"))]);
    assert!(is_done(&ask(&mut app, &[wrote])[0]));
    app.ask_opens();
    ask(&mut app, &[look(None)]);
    let send = steps(list(&stand), &[(3, Work::Press)]);
    let came = ask(&mut app, std::slice::from_ref(&send)).remove(0);
    assert!(asks(&came).ends_with("“Message @Mallory” has “see you at 9”."));
    // The field has gone, and nobody can tell what would be sent.
    stand.room().controls.remove(1);
    let next = answer(&mut app, &came, true);
    assert!(asks(&next).ends_with("Sable can’t read “Message @Mallory” now."));
    assert_eq!(stand.log(), ["type \"see you at 9\" into Message @Mallory"]);
    app.bar.writable = false;
}
/// Law: letters that stand in a field are told, whoever ended it.
#[test]
fn what_was_begun_is_told_with_its_letters() {
    let _com = events::Apartment::enter();
    let stand = Stand::new();
    let mut app = shell(&stand);
    stand.room().touch = Some(3);
    let act = steps(1, &[(1, Work::Switch(true)), (2, write("hello"))]);
    let came = ask(&mut app, &[look(None), act]).remove(1);
    let says = "You took over, so Sable stopped. 3 of 5 characters are in “Message”. \
                Say “go on” to continue";
    assert_eq!(self::says(&came), says);

    // The stop of the person comes in the middle of the letters.
    let here = || {
        let mut here = inside_of(&stand);
        here.viewed = app.acts.viewed.clone();
        here
    };
    let list = stand.room().list;
    let both = |list| {
        let work = [(1, Work::Switch(false)), (2, write("hello"))];
        steps(list, &work)
    };
    stand.room().touch = Some(4);
    let now = here();
    let stop = now.stop.clone();
    // The stand stops when it is asked for the letters.
    stand.room().stops = Some(stop);
    let worked = work::work(&now, &both(list));
    assert_eq!(worked.outcome, Outcome::Stopped);
    let left = worked.left.as_deref();
    assert_eq!(
        left,
        Some("“Mute” is off. 4 of 5 characters are in “Message”")
    );

    // What fails after a step that was done says both.
    let now = here();
    let gone = steps(list, &[(1, Work::Switch(true)), (9, Work::Press)]);
    let worked = work::work(&now, &gone);
    let says = "“Mute” is on. That control isn’t there anymore";
    assert_eq!(worked.outcome, not(says));
    app.bar.writable = false;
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
    assert!(matches!(came, Outcome::Listed(_)), "{came:?}");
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
