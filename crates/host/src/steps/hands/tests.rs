//! What the shell makes of the line round a window. What needs a window is on
//! a desktop of its own, with one that belongs to the test.
use super::super::tests::{line, shell};
use super::*;
use crate::stage;
use platform_win::hands::Hold;
use std::sync::mpsc::TryRecvError;
use std::time::Duration;

fn takes(app: &mut App) -> Receiver<Instant> {
    let (said, rx) = channel();
    app.deed_takes(7, "Notepad".into(), said);
    rx
}
fn painted(app: &mut App) {
    let at = app.notch_at;
    app.screens[at].notch_surface_mut().dirty = false;
    app.deed_read()
}
/// Another display, with a Notch of its own at rest.
fn second(app: &mut App) -> usize {
    let mut screen = Screen::new();
    (screen.connected, screen.notch_wanted) = (true, true);
    let island = Island {
        state: State::Rest,
        ..Default::default()
    };
    screen.notch = Some((Surface::new(false).unwrap(), island));
    app.screens.push(screen);
    app.screens.len() - 1
}

#[test]
fn it_is_read_on_the_notch_before_the_line_may_close() {
    let (_com, mut app) = shell();
    let rx = takes(&mut app);
    let steps = app.deed_steps();
    assert!(steps.running() && steps.grip() == Grip::Closed);
    assert_eq!(steps.words(), "Typing in Notepad");
    // Said, and not yet drawn: nobody has read it.
    app.deed_read();
    assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));
    painted(&mut app);
    assert!(rx.try_recv().unwrap().elapsed() < Duration::from_secs(1));
    // A Notch that is out of sight says nothing to anybody.
    let rx = takes(&mut app);
    let at = app.notch_at;
    app.screens[at].notch_surface_mut().shown = false;
    painted(&mut app);
    assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));
}

#[test]
fn the_notch_shows_whose_the_keys_are() {
    let (_com, mut app) = shell();
    let _rx = takes(&mut app);
    app.deed_let_go(Ended::Touched);
    assert_eq!(app.deed_steps().grip(), Grip::Open);
    assert_eq!(app.deed_steps().words(), "Paused for you");
    // It served the step it was for, and is no line of the list.
    app.deed_line(line("Wrote it", acts::At::Seen));
    assert_eq!(app.deed_steps().run.len(), 1);
    // Done with the keys: the line stands until it is seen to go home.
    let _rx = takes(&mut app);
    app.deed_let_go(Ended::Done);
    assert_eq!(app.deed_steps().grip(), Grip::Closed);
    // The end of the last question is the end of the amber.
    let (reply, answer) = channel();
    let names = ["Send", "Don’t send"].map(String::from).into();
    app.deed_question("Send it?".into(), names, true, reply);
    app.deed_let_go(Ended::Asked);
    assert_eq!(app.deed_steps().grip(), Grip::Asks);
    app.deed_answer(Some(0));
    assert_eq!(answer.recv(), Ok(Some(1)));
    assert_eq!(app.deed_steps().grip(), Grip::Open);
    // And with the words all of it goes.
    app.deed_stop();
    app.deed_steps_mut().clear();
    app.deed_shown();
    assert_eq!(app.deed_steps().grip(), Grip::Free);
}

#[test]
fn every_notch_says_it_and_can_end_it() {
    let (_com, mut app) = shell();
    let other = second(&mut app);
    // A run without the keys is told of where it was asked for.
    app.deed_line(line("Opening Notepad", acts::At::Doing));
    assert!(!app.screens[other].island().steps.shows());
    let _rx = takes(&mut app);
    let there = |app: &App| {
        let steps = &app.screens[other].island().steps;
        (steps.running(), steps.words(), steps.grip())
    };
    let says = "Typing in Notepad".to_owned();
    assert_eq!(there(&app), (true, says.clone(), Grip::Closed));
    assert_eq!(app.deed_steps().words(), says);
    // The stop there is the stop here.
    app.deed_press(Control::StopRun);
    assert_eq!(there(&app), (false, String::new(), Grip::Free));
    // Keys were on their way.
    let says = "Stopped. A step may have been done.";
    assert_eq!(app.deed_steps().words(), says);
    assert_eq!(app.deeds.chosen, Some(Chosen::Stop));
}

/// All of it together: Sable takes a real window, and the shell says so,
/// stops it and asks in the middle of it.
#[test]
fn the_shell_and_the_line_go_together() {
    stage::run(
        "steps::hands::tests::the_shell_and_the_line_go_together",
        || {
            let own = stage::App::own("plain");
            let window = own.window;
            let (_com, mut app) = shell();
            let hold = app.deed_hold();
            let take = |app: &mut App| {
                let hold = hold.clone();
                let taken = std::thread::spawn(move || hold.take(HWND(window as _), "Notepad"));
                while !taken.is_finished() {
                    app.deed_heard();
                    painted(app);
                    std::thread::sleep(Duration::from_millis(4))
                }
                app.deed_heard();
                let pass = taken.join().unwrap().unwrap();
                assert!(pass.valid());
                assert_eq!(app.deed_steps().grip(), Grip::Closed);
                pass
            };
            let hear = |app: &mut App, grip: Grip| {
                let end = Instant::now() + Duration::from_secs(2);
                while app.deed_steps().grip() != grip {
                    app.deed_heard();
                    assert!(Instant::now() < end, "never {grip:?}");
                    std::thread::sleep(Duration::from_millis(2))
                }
            };
            // The stop makes the pass void before it draws anything.
            let pass = take(&mut app);
            assert!(app.deed_stop() && !pass.valid());
            hear(&mut app, Grip::Free);
            // So does a question.
            let pass = take(&mut app);
            let (reply, _answer) = channel();
            let names = ["Send", "Don’t send"].map(String::from).into();
            app.deed_question("Send it?".into(), names, true, reply);
            assert!(!pass.valid());
            hear(&mut app, Grip::Asks);
            app.deed_answer(Some(0));
            // A touch leaves it open, and it closes again when asked to.
            let pass = take(&mut app);
            pass.end(Ended::Touched);
            hear(&mut app, Grip::Open);
            // Two steps in a row: the line does not run round for the second.
            let pass = take(&mut app);
            pass.end(Ended::Done);
            let again = Instant::now();
            let pass = take(&mut app);
            assert!(again.elapsed() < Duration::from_millis(200));
            pass.end(Ended::Done);
            hear(&mut app, Grip::Free);
        },
    )
}

/// `SABLE_REVIEW` names a folder: the plate in each style, on white and on
/// black.
#[test]
fn a_display_without_a_notch_has_the_words_on_the_line() {
    stage::run(
        "steps::hands::tests::a_display_without_a_notch_has_the_words_on_the_line",
        || {
            let own = stage::App::own("plain");
            let (_com, mut app) = shell();
            app.deed_hold();
            let (said, rx) = channel();
            app.deed_takes(own.window, "Notepad".into(), said);
            let there = app.deed_there();
            // The stage has the displays of this PC, and the shell its own.
            let at = there.unwrap_or(app.notch_at);
            assert!(app.deeds.hands.plate.is_none(), "the Notch there says it");
            app.screens[at].notch_surface_mut().shown = false;
            app.screens[at].notch_wanted = false;
            app.deeds.apart.echo(&app.screens[at].island().steps);
            app.deed_shown();
            let Some((says, image)) = &app.deeds.hands.plate else {
                assert!(there.is_none());
                return;
            };
            assert!(says.starts_with("Typing in Notepad"));
            let scale = app.screens[at].scale;
            assert_eq!(image.height, (PLATE * scale).ceil() as u32);
            assert!(image.width > image.height * 5);
            if let Some(folder) = std::env::var_os("SABLE_REVIEW") {
                let file = std::path::Path::new(&folder).join("plate.png");
                std::fs::write(file, encode_png(image).unwrap()).unwrap()
            }
            drop(rx)
        },
    )
}
