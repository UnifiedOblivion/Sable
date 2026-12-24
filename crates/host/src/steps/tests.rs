//! What the Notch does with Ask's work, in a shell that shows nothing: no
//! window is on a display, no key is taken and no sound is made.
use super::*;
use crate::access::{Place, What};
use std::time::Duration;

pub(super) struct Com;
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { windows::Win32::System::Com::CoUninitialize() }
    }
}
/// A shell on one display, after what has to outlive it.
pub(super) fn shell() -> (Com, App) {
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() }
    let mut app = App::new(false).unwrap();
    app.island_state(State::Rest);
    app.screens[app.notch_at].notch_surface_mut().shown = true;
    (Com, app)
}
pub(super) fn line(says: &str, at: acts::At) -> Line {
    Line {
        says: says.into(),
        app: None,
        at,
    }
}
fn quit() -> Act {
    Act::Quit {
        app: Some("Discord".into()),
        force: false,
    }
}
fn done(app: &mut App, says: &str, undo: Option<u64>) {
    let says = says.into();
    let undo = undo.map(acts::Undo);
    let done = Outcome::Done { says, undo };
    assert!(app.deed_outcome(&quit(), done, Sent::Words));
}
fn confirm(app: &mut App, held: u64) {
    let ask = Outcome::Confirm {
        asks: "Restart this PC now?".into(),
        yes: "Restart".into(),
        no: "Not now".into(),
        held,
    };
    let act = Act::Power {
        kind: Power::Restart,
    };
    assert!(app.deed_outcome(&act, ask, Sent::Words));
}
fn which(app: &mut App) {
    let ask = Outcome::Which {
        asks: "Which Teams?".into(),
        answers: ["Teams", "Teams (work)", "Teams Rooms", "Teams Web"]
            .map(String::from)
            .into(),
    };
    assert!(app.deed_outcome(&quit(), ask, Sent::Words));
}
/// The question has stood for so many seconds.
pub(super) fn stood(app: &mut App, seconds: f32) {
    app.deed_steps_mut().span.at = Some(Instant::now() - Duration::from_secs_f32(seconds));
}
/// The keyboard comes to the Notch before its answers are out, and goes to
/// the first of them once they are.
fn enter(app: &mut App) -> Place {
    let place = Place::Notch(app.notch_at);
    app.keys_on(place, What::Notch(Control::Expand)).unwrap();
    app.island_mut().update(1., true);
    app.keys_settle();
    place
}
/// So many seconds go by for the words on the line.
pub(super) fn wait(app: &mut App, seconds: f64) {
    app.deed_tick(app.deeds.at + seconds)
}

#[test]
fn what_was_done_is_told_for_two_seconds_and_can_be_undone_for_ten() {
    let (_com, mut app) = shell();
    done(&mut app, "Discord closed", Some(7));
    let steps = app.deed_steps();
    assert_eq!(
        (steps.words().as_str(), steps.mark()),
        ("Discord closed", At::Seen)
    );
    assert_eq!(steps.key(), Some(&Key::Undo));
    assert!(app.deed_due().is_some_and(|s| s <= TOLD + 0.02));
    wait(&mut app, 1.9);
    assert!(app.deed_steps().speaks());
    wait(&mut app, 0.2);
    assert!(!app.deed_steps().speaks() && app.deed_steps().shows());
    // It is taken back with one click, and only once.
    app.deed_press(Control::Undo);
    assert_eq!(app.deeds.chosen.take(), Some(Chosen::Undo(acts::Undo(7))));
    app.deed_press(Control::Undo);
    assert_eq!(app.deeds.chosen, None);

    done(&mut app, "Discord closed", Some(8));
    wait(&mut app, 2.1);
    stood(&mut app, BACK + 0.1);
    wait(&mut app, 0.1);
    assert!(!app.deed_steps().shows());
    assert_eq!(app.deed_due(), None, "nothing is left to wait for");
    app.deed_press(Control::Undo);
    assert_eq!(app.deeds.chosen, None, "its time is over");
}
#[test]
fn words_nobody_can_see_wait_for_the_reader() {
    let (_com, mut app) = shell();
    done(&mut app, "Dark mode is on", None);
    app.island_state(State::Expanded);
    wait(&mut app, 4.);
    assert!(app.deed_steps().speaks());
    app.island_state(State::Rest);
    // The pointer on them keeps them as well, but not for good.
    app.island_mut().hover.target = Some(Control::Expand);
    wait(&mut app, 4.);
    assert!(app.deed_steps().speaks());
    wait(&mut app, HELD);
    wait(&mut app, 3.);
    assert!(!app.deed_steps().shows());
}
#[test]
fn only_what_was_read_back_is_told_as_done() {
    let (_com, mut app) = shell();
    let says = || "Apple Music at 30%".to_owned();
    for (outcome, mark, how) in [
        (
            Outcome::Done {
                says: says(),
                undo: None,
            },
            At::Seen,
            How::Done,
        ),
        (Outcome::Already { says: says() }, At::Seen, How::Done),
        (Outcome::Unseen { says: says() }, At::Unseen, How::Unseen),
        (
            Outcome::Not {
                says: says(),
                offer: None,
            },
            At::Failed,
            How::Failed,
        ),
    ] {
        app.deed_outcome(&quit(), outcome, Sent::Words);
        assert_eq!(app.deed_steps().mark(), mark);
        assert_eq!(app.deeds.records[0].how, how);
        if mark != At::Seen {
            wait(&mut app, TOLD);
            assert!(app.deed_steps().speaks(), "trouble takes longer to read");
        }
    }
}
#[test]
fn a_question_is_yes_only_to_who_says_yes() {
    let (_com, mut app) = shell();
    let yes = Control::Answer(1);
    // Nobody answers.
    confirm(&mut app, 1);
    assert_eq!(app.island().state, State::Steps);
    stood(&mut app, WAIT - 1.);
    wait(&mut app, 0.1);
    assert_eq!(app.deeds.chosen, None);
    stood(&mut app, WAIT + 0.1);
    wait(&mut app, 0.1);
    assert_eq!(app.deeds.chosen.take(), Some(Chosen::No(1)));
    assert_eq!(app.island().state, State::Rest);
    // A click and a key that were on their way already.
    confirm(&mut app, 2);
    app.island_click(yes).unwrap();
    let place = enter(&mut app);
    app.keys_key(VK_RIGHT, false, false, false).unwrap();
    assert!(app.keyed_to(What::Notch(yes)));
    app.keys_key(VK_RETURN, false, false, false).unwrap();
    assert_eq!(app.deeds.chosen, None);
    assert!(app.deed_steps().asks() && app.keyed(place));
    stood(&mut app, 0.6);
    app.keys_key(VK_RETURN, false, false, false).unwrap();
    assert_eq!(app.deeds.chosen.take(), Some(Chosen::Yes(2)));
    // The safe answer has the keyboard first, also in a run, whose stop
    // stands beside the question. And Esc is no.
    app.deed_line(line("Reading the window", acts::At::Doing));
    confirm(&mut app, 3);
    stood(&mut app, 0.6);
    enter(&mut app);
    assert!(app.keyed_to(What::Notch(Control::Answer(0))));
    app.keys_key(VK_RETURN, false, false, false).unwrap();
    assert_eq!(app.deeds.chosen.take(), Some(Chosen::No(3)));
    confirm(&mut app, 4);
    app.deed_escaped();
    assert_eq!(app.deeds.chosen.take(), Some(Chosen::No(4)));
    // One that comes while the other waits makes that one void.
    confirm(&mut app, 5);
    confirm(&mut app, 6);
    stood(&mut app, 0.6);
    app.island_click(yes).unwrap();
    assert_eq!(app.deeds.chosen.take(), Some(Chosen::Yes(6)));
}
#[test]
fn one_of_three_is_chosen_by_click_by_number_and_by_key() {
    let (_com, mut app) = shell();
    let digit = VIRTUAL_KEY(0x32);
    which(&mut app);
    let Some(Ask::Which(answers)) = &app.deed_steps().ask else {
        panic!("not a choice")
    };
    assert_eq!(answers.len(), island::steps::ANSWERS);
    stood(&mut app, 0.6);
    app.island_click(Control::Answer(2)).unwrap();
    assert_eq!(app.deeds.chosen.take(), Some(Chosen::Which(Some(2))));
    which(&mut app);
    enter(&mut app);
    app.keys_key(digit, false, false, false).unwrap();
    assert_eq!(app.deeds.chosen, None, "half a second has not gone by");
    stood(&mut app, 0.6);
    app.keys_key(VIRTUAL_KEY(0x34), false, false, false)
        .unwrap();
    assert_eq!(app.deeds.chosen, None, "there is no fourth");
    app.keys_key(digit, false, false, false).unwrap();
    assert_eq!(app.deeds.chosen.take(), Some(Chosen::Which(Some(1))));
    which(&mut app);
    app.island_click(Control::Dismiss).unwrap();
    assert_eq!(app.deeds.chosen.take(), Some(Chosen::Which(None)));
}
#[test]
fn every_way_to_stop_ends_the_run_at_once() {
    let (_com, mut app) = shell();
    let ways: [fn(&mut App); 4] = [
        |app| app.island_click(Control::StopRun).unwrap(),
        |app| app.deed_escaped(),
        |app| app.trigger_hotkey_action(HotkeyAction::Ask).unwrap(),
        |app| {
            app.deed_stop();
        },
    ];
    for stop in ways {
        app.deed_line(line("Opened Apple Music", acts::At::Seen));
        app.deed_line(line("Searching", acts::At::Doing));
        assert!(app.deed_steps().running());
        stop(&mut app);
        assert_eq!(app.deeds.chosen.take(), Some(Chosen::Stop));
        let steps = app.deed_steps();
        assert!(!steps.running());
        // The search was with the app already.
        let says = "Stopped. 1 step completed. Another step may have been done.";
        assert_eq!(steps.words(), says);
        assert_eq!(steps.run[1].mark, At::Unseen);
        assert!(!app.voice_engine.is_active(), "it does not listen instead");
        // What acts says the same a moment later. It is not told twice.
        let records = app.deeds.records.len();
        app.deed_outcome(&quit(), Outcome::Stopped, Sent::Words);
        assert_eq!(app.deed_steps().words(), says);
        assert_eq!(app.deeds.records.len(), records);
        assert_eq!(app.deeds.records[0].sent, Sent::Words);
        assert!(!app.deed_stop());
    }
}
/// The attack: Sable says that nothing was done, and the act was on its way.
#[test]
fn review_a_stop_does_not_say_that_nothing_was_done() {
    let (_com, mut app) = shell();
    let mut wrong = vec![];
    // Used, and not seen to change. Then the next step, and the stop.
    let sent = "Tried “Send”, but nothing changed yet";
    app.deed_line(line(sent, acts::At::Unseen));
    app.deed_line(line("Working in the window", acts::At::Doing));
    app.deed_stop();
    wrong.push(app.deed_steps().words());
    // An act is under way as it is stopped, and is done all the same.
    app.deed_line(line("Quitting Discord", acts::At::Doing));
    app.deed_stop();
    wrong.push(app.deed_steps().words());
    let done = Outcome::Done {
        says: "Discord is closed".into(),
        undo: None,
    };
    // The run hears of it, and so does the person.
    app.deed_did(&quit(), &done);
    assert_eq!(app.deed_steps().words(), "Stopped. Discord is closed");
    assert_eq!(app.deeds.records[0].says, "Stopped. Discord is closed");
    assert_eq!(app.deeds.records[0].how, How::Stopped);
    println!("{wrong:?}");
    for says in &wrong {
        assert!(says.contains("may have been done"), "{says}");
        assert!(!says.contains("Nothing"), "{says}");
    }

    // A request later nobody wants to hear of it.
    app.deed_line(line("Opening Steam", acts::At::Doing));
    app.deed_stop();
    app.ask_opens();
    let says = app.deed_steps().words();
    app.deed_did(&quit(), &done);
    assert_eq!(app.deed_steps().words(), says);
    // Where only a question was open, nothing changed, and that is said.
    app.deed_line(line("Working in the window", acts::At::Doing));
    confirm(&mut app, 3);
    app.deed_stop();
    assert_eq!(app.deed_steps().words(), "Stopped. Nothing changed.");
}
/// The offer after an answer stands under what the run has done, or under
/// that it has done nothing.
#[test]
fn an_offer_after_the_answer_tells_what_was_done() {
    let (_com, mut app) = shell();
    let done = Outcome::Done {
        says: "Discord is closed".into(),
        undo: None,
    };
    for (acts, says) in [
        (0, "Nothing changed on this PC"),
        (1, "1 step completed"),
        (2, "2 steps completed"),
    ] {
        for _ in 0..acts {
            app.deed_did(&quit(), &done)
        }
        app.deed_instead(voice::task::Instead::Act(acts::Offer {
            label: "Open".into(),
            act: Box::new(quit()),
        }));
        app.deed_over();
        app.deed_later();
        assert!(app.deed_steps().words().starts_with(says), "{says}");
        app.deed_steps_mut().clear();
        app.deed_over();
    }
}
#[test]
fn a_question_in_a_run_goes_back_to_the_run() {
    let (_com, mut app) = shell();
    app.deed_line(line("Reading the window", acts::At::Doing));
    confirm(&mut app, 9);
    app.deed_hears(true);
    assert!(app.deed_steps().hears());
    stood(&mut app, 1.);
    app.deed_answer(Some(1));
    assert_eq!(app.deeds.chosen.take(), Some(Chosen::Yes(9)));
    let steps = app.deed_steps();
    assert!(steps.running() && !steps.hears());
    assert_eq!(steps.words(), "Reading the window");
    assert_eq!(app.island().state, State::Rest);
}
#[test]
fn a_test_takes_no_key_from_any_app() {
    let (_com, mut app) = shell();
    app.bar.writable = true;
    app.deed_line(line("Reading the window", acts::At::Doing));
    confirm(&mut app, 1);
    assert!(!app.deeds.escape && !armed(&app));
    app.bar.writable = false;
}
#[test]
fn it_is_said_over_a_full_screen_app_and_then_gone() {
    let (_com, mut app) = shell();
    let s = app.notch_at;
    app.screens[s].fullscreen = true;
    assert!(!app.screens[s].notch_visible());
    done(&mut app, "Volume at 40%", Some(1));
    assert!(app.screens[s].notch_visible());
    wait(&mut app, 2.1);
    assert!(!app.screens[s].notch_visible());
}
#[test]
fn a_notch_that_goes_away_leaves_no_question_behind() {
    let (_com, mut app) = shell();
    let s = app.notch_at;
    confirm(&mut app, 4);
    app.screens[s].notch_wanted = false;
    wait(&mut app, 0.1);
    assert_eq!(app.deeds.chosen.take(), Some(Chosen::No(4)));
    assert!(!app.screens[s].island().steps.shows());
    // With no other place to ask in, the answer is no from the start.
    app.bar.prefs.side_notch = false;
    for screen in &mut app.screens {
        screen.notch_wanted = false
    }
    let ask = Outcome::Which {
        asks: "Which?".into(),
        answers: vec!["One".into()],
    };
    assert!(!app.deed_outcome(&quit(), ask, Sent::Nothing));
}
#[test]
fn without_a_notch_the_side_notch_asks_and_its_buttons_answer() {
    let (_com, mut app) = shell();
    for screen in &mut app.screens {
        screen.notch_wanted = false
    }
    let ask = |app: &mut App, held| {
        // Where it is out of sight it is no place to ask in.
        app.side_notch.away = true;
        let may = || Outcome::Confirm {
            asks: "Quit Discord?".into(),
            yes: "Quit".into(),
            no: "Keep".into(),
            held,
        };
        assert!(!app.deed_outcome(&quit(), may(), Sent::Nothing));
        app.side_notch.away = false;
        assert!(app.deed_outcome(&quit(), may(), Sent::Nothing));
        assert!(app.deed_calls() && app.deed_beside().is_some());
    };
    ask(&mut app, 1);
    // Too soon after it came, a press was meant for something else.
    app.deed_pick(1);
    assert_eq!(app.deeds.chosen, None);
    stood(&mut app, 0.6);
    app.deed_pick(1);
    assert_eq!(app.deeds.chosen.take(), Some(Chosen::Yes(1)));
    ask(&mut app, 2);
    stood(&mut app, 0.6);
    app.deed_pick(0);
    assert_eq!(app.deeds.chosen.take(), Some(Chosen::No(2)));
    // One of three names, or none of them, which is the last button.
    for (k, chosen) in [(1, Some(1)), (3, None)] {
        app.side_notch.away = false;
        which(&mut app);
        stood(&mut app, 0.6);
        app.deed_pick(k);
        assert_eq!(app.deeds.chosen.take(), Some(Chosen::Which(chosen)));
    }
    // The one button of a run ends it, and the one of an end takes it back.
    app.deed_line(line("Reading the window", acts::At::Doing));
    assert!(!app.deed_calls());
    app.deed_pick(0);
    assert_eq!(app.deeds.chosen.take(), Some(Chosen::Stop));
    done(&mut app, "Volume at 40%", Some(7));
    assert!(!app.deed_calls());
    app.deed_pick(0);
    assert_eq!(app.deeds.chosen.take(), Some(Chosen::Undo(acts::Undo(7))));
    assert!(app.deed_beside().is_none());
}
#[test]
fn a_list_closes_behind_the_reader_and_a_notice_leaves_a_question_alone() {
    let (_com, mut app) = shell();
    for says in ["One", "Two", "Three"] {
        app.deed_line(line(says, acts::At::Doing))
    }
    app.island_click(Control::Steps).unwrap();
    assert_eq!(app.island().state, State::Steps);
    wait(&mut app, AWAY + 0.1);
    assert_eq!(app.island().state, State::Rest);
    app.deed_outcome(&quit(), Outcome::Stopped, Sent::Nothing);
    confirm(&mut app, 1);
    app.notice("Copied text");
    assert_eq!(app.island().state, State::Steps);
    assert!(app.deed_steps().asks());
}
#[test]
fn settings_lists_the_newest_acts_and_no_more_than_it_keeps() {
    let (_com, mut app) = shell();
    for n in 0..KEPT + 3 {
        done(&mut app, &format!("Act {n}"), None)
    }
    assert_eq!(app.deeds.records.len(), KEPT);
    assert_eq!(app.deeds.records[0].says, format!("Act {}", KEPT + 2));
    assert_eq!(app.deeds.records[0].sent, Sent::Words);
    // The page knows each of these by its name.
    for (sent, name) in [
        (Sent::Nothing, "nothing"),
        (Sent::Voice, "voice"),
        (Sent::Words, "words"),
        (Sent::Controls, "controls"),
        (Sent::Picture, "picture"),
    ] {
        assert_eq!(serde_json::json!(sent), name)
    }
    // A no and a stop hide nothing of what had been sent by then.
    confirm(&mut app, 1);
    app.deed_answer(None);
    let no = &app.deeds.records[0];
    assert_eq!((no.how, no.sent), (How::Declined, Sent::Words));
    app.deed_line(line("Reading the window", acts::At::Doing));
    confirm(&mut app, 2);
    app.deed_stop();
    let stopped = &app.deeds.records[0];
    assert_eq!((stopped.how, stopped.sent), (How::Stopped, Sent::Words));
}
