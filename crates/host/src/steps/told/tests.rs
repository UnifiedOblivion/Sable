//! A run as the pipeline tells it, on a shell that shows nothing.
use super::super::tests::{line, shell, stood, wait};
use super::*;
use platform_win::preferences::Consent;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::Duration;
use voice::http::{AskReply, AskRequest, SttRequest, Transport, VoiceError};
use voice::pipeline::{Mode, PipelineConfig};

fn doing(says: &str) -> Line {
    line(says, acts::At::Doing)
}
fn seen(says: &str) -> Line {
    line(says, acts::At::Seen)
}
fn failed(says: &str) -> Line {
    line(says, acts::At::Failed)
}
fn listed(app: &App) -> Vec<(&str, At)> {
    let run = app.deed_steps().run.iter();
    run.map(|s| (s.says.as_str(), s.mark)).collect()
}
fn asks(app: &mut App, may: bool, answers: &[&str]) -> Receiver<Option<usize>> {
    let (reply, rx) = channel();
    let answers = answers.iter().map(|a| (*a).to_owned()).collect();
    app.deed_question("Open Steam?".into(), answers, may, reply);
    rx
}
fn done(app: &mut App, undo: Option<u64>) {
    let act = Act::Open {
        app: "Steam".into(),
    };
    let outcome = Outcome::Done {
        says: "Steam is open".into(),
        undo: undo.map(acts::Undo),
    };
    app.deed_did(&act, &outcome)
}

#[test]
fn the_list_is_the_run_s_own_and_ends_with_what_it_says() {
    let (_com, mut app) = shell();
    app.deed_run(vec![doing("Reading the window")]);
    // That only served the next step, and never failed to be seen.
    app.deed_run(vec![doing("Pressing Play")]);
    assert_eq!(listed(&app), [("Pressing Play", At::Doing)]);
    app.deed_run(vec![seen("Playing Nocturne")]);
    app.deed_run(vec![seen("Playing Nocturne"), doing("Turning it down")]);
    app.deed_run(vec![seen("Playing Nocturne"), failed("Volume not found")]);
    assert_eq!(
        listed(&app),
        [
            ("Playing Nocturne", At::Seen),
            ("Volume not found", At::Failed)
        ]
    );
    let says = "Playing Nocturne. Volume not found.";
    app.deed_ran(says.into(), Ended::Failed);
    let steps = app.deed_steps();
    assert!(!steps.running() && steps.mark() == At::Failed);
    assert_eq!(steps.words(), says);
    assert_eq!(app.deeds.records[0].how, How::Failed);
    // The next run starts with an empty list.
    app.deed_over();
    app.deed_run(vec![doing("Opening Steam")]);
    assert_eq!(listed(&app), [("Opening Steam", At::Doing)]);
}
#[test]
fn a_run_can_be_taken_back_where_all_that_it_did_has_a_way() {
    let (_com, mut app) = shell();
    for (undos, key) in [
        (&[Some(7)][..], Some(&Key::Undo)),
        (&[None], None),
        // What was asked for in one go is taken back in one go.
        (&[Some(7), Some(8)], Some(&Key::Undo)),
        (&[Some(7), None], None),
        (&[None, Some(8)], None),
    ] {
        app.deed_run(vec![doing("Opening Steam")]);
        for undo in undos {
            done(&mut app, *undo)
        }
        app.deed_run(vec![seen("Steam is open")]);
        app.deed_ran("Steam is open.".into(), Ended::Done);
        assert_eq!(app.deed_steps().key(), key, "{undos:?}");
        assert_eq!(app.deed_steps().words(), "Steam is open");
        app.deed_over()
    }
    app.deeds.chosen = None;
    app.deed_run(vec![doing("Opening Steam")]);
    done(&mut app, Some(9));
    app.deed_ran("Steam is open.".into(), Ended::Done);
    app.deed_press(Control::Undo);
    assert_eq!(app.deeds.chosen.take(), Some(Chosen::Undo(acts::Undo(9))));
}
#[test]
fn a_yes_reaches_the_run_as_a_yes_and_everything_else_as_none() {
    let (_com, mut app) = shell();
    let may = ["Open", "Don’t"];
    for (press, n) in [
        (Control::Answer(0), Some(1)),
        (Control::Answer(1), Some(0)),
        (Control::Dismiss, None),
    ] {
        let rx = asks(&mut app, true, &may);
        let Some(Ask::May { no, yes }) = &app.deed_steps().ask else {
            panic!("no question")
        };
        assert_eq!((no.as_str(), yes.as_str()), ("Don’t", "Open"));
        stood(&mut app, 0.6);
        assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));
        app.deed_press(press);
        assert_eq!(rx.try_recv(), Ok(n));
    }
    // Nobody answers.
    let rx = asks(&mut app, true, &may);
    stood(&mut app, WAIT + 0.1);
    wait(&mut app, 0.1);
    assert_eq!(rx.try_recv(), Ok(None));
    assert!(!app.deed_steps().shows(), "the run says what comes of it");
    // Names keep the places they had.
    let rx = asks(&mut app, false, &["Teams", "Teams (work)"]);
    assert!(matches!(&app.deed_steps().ask, Some(Ask::Which(names)) if names.len() == 2));
    stood(&mut app, 0.6);
    app.deed_press(Control::Answer(0));
    assert_eq!(rx.try_recv(), Ok(Some(0)));
    // Where nobody can see it, it is a no at once.
    app.bar.prefs.side_notch = false;
    for screen in &mut app.screens {
        screen.notch_wanted = false
    }
    let rx = asks(&mut app, true, &may);
    assert_eq!(rx.try_recv(), Err(TryRecvError::Disconnected));
}
#[test]
fn a_no_is_told_as_a_no_and_not_as_a_failure() {
    let (_com, mut app) = shell();
    app.deed_run(vec![doing("Opening Steam")]);
    let _rx = asks(&mut app, true, &["Open", "Don’t"]);
    app.deed_answer(Some(0));
    app.deed_run(vec![failed("Left as it is.")]);
    assert_eq!(listed(&app), [("Left as it is.", At::Left)]);
    // The rest was done, and only the no is missing.
    app.deed_run(vec![failed("Left as it is."), seen("Louder")]);
    app.deed_ran("Louder. Left as it is.".into(), Ended::Failed);
    assert_eq!(app.deed_steps().mark(), At::Left);
    assert_eq!(app.deeds.records[0].how, How::Declined);
    app.deed_over();
    // One that failed without a question is a failure.
    app.deed_run(vec![failed("Steam is not here")]);
    app.deed_ran("Steam is not here.".into(), Ended::Failed);
    assert_eq!(app.deed_steps().mark(), At::Failed);
}
#[test]
fn what_left_the_pc_is_told_by_the_farthest_that_went() {
    let (_com, mut app) = shell();
    let look = |app: &mut App, picture, outcome: Outcome| {
        let act = Act::Look {
            app: "Slack".into(),
            find: None,
            picture,
        };
        app.deed_did(&act, &outcome)
    };
    let read = || Outcome::Listed(Default::default());
    let not = || Outcome::Not {
        says: "Not open".into(),
        offer: None,
    };
    let mut go = |mode, looks: Vec<(bool, Outcome)>| {
        app.bar.prefs.voice_mode = mode;
        app.deed_run(vec![doing("Reading the window")]);
        for (picture, outcome) in looks {
            look(&mut app, picture, outcome)
        }
        app.deed_ran("Sent.".into(), Ended::Done);
        app.deed_over();
        app.deeds.records[0].sent
    };
    let cloud = VoiceMode::Cloud;
    assert_eq!(go(cloud, vec![]), Sent::Words);
    assert_eq!(go(cloud, vec![(false, read())]), Sent::Controls);
    let both = vec![(true, read()), (false, read())];
    assert_eq!(go(cloud, both), Sent::Picture);
    // A window that was not read was not sent.
    assert_eq!(go(cloud, vec![(true, not())]), Sent::Words);
    assert_eq!(go(VoiceMode::Local, vec![(true, read())]), Sent::Nothing);
}
#[test]
fn a_new_take_ends_the_run_and_its_question() {
    let (_com, mut app) = shell();
    app.deed_run(vec![seen("Steam is open"), doing("Searching")]);
    let rx = asks(&mut app, true, &["Open", "Don’t"]);
    app.cancel_voice_inner(false);
    assert_eq!(rx.try_recv(), Err(TryRecvError::Disconnected));
    let steps = app.deed_steps();
    assert!(!steps.running() && !steps.asks());
    assert_eq!(steps.words(), "Stopped. 1 step completed.");
    // A question before the first step leaves nothing behind.
    let _rx = asks(&mut app, true, &["Allow", "Don’t allow"]);
    app.cancel_voice_inner(false);
    assert!(!app.deed_steps().shows());
}

/// A model that quits an app, whatever it is asked.
struct Model;
impl Transport for Model {
    fn transcribe(&self, _: &SttRequest<'_>) -> std::result::Result<String, VoiceError> {
        unreachable!("it was typed")
    }
    fn ask(&self, _: &AskRequest<'_>) -> std::result::Result<AskReply, VoiceError> {
        Ok(AskReply {
            text: "Discord is a chat app.".into(),
            sources: vec![],
        })
    }
    fn complete(
        &self,
        _: serde_json::Value,
        _: &mut dyn FnMut(&str),
    ) -> std::result::Result<serde_json::Value, VoiceError> {
        Ok(
            serde_json::json!({"choices":[{"message":{"tool_calls":[{"id":"a","function":{
            "name":"app","arguments":r#"{"do":"quit","app":"Discord"}"#}}]}}]}),
        )
    }
}
/// Let the pipeline run until `ready`, as the message loop would.
fn until(app: &mut App, ready: impl Fn(&App) -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !ready(app) {
        assert!(Instant::now() < end, "it never came");
        std::thread::sleep(Duration::from_millis(5));
        app.voice_tick(now())
    }
}
fn ask(app: &mut App, words: &str) {
    let config = PipelineConfig {
        acts: true,
        typed: Some(words.into()),
        audible_tts: false,
        speak_replies: false,
        preferences: app.bar.prefs.clone(),
        ..Default::default()
    };
    app.island_mut().asking = true;
    app.island_state(State::Active);
    app.voice_engine.submit_capture(
        voice::pipeline::synthetic_capture(440., 10),
        Mode::Ask { web_search: false },
        config,
        None,
        Arc::new(Model),
    )
}

#[test]
fn a_typed_request_asks_first_then_says_how_it_ended_and_what_else_there_is() {
    let (_com, mut app) = shell();
    app.bar.prefs.voice_mode = VoiceMode::Cloud;
    app.bar.prefs.ask_model_acts = Consent::Unasked;
    ask(&mut app, "could you please get rid of Discord");
    until(&mut app, |a| a.deed_steps().asks());
    assert_eq!(app.island().state, State::Steps);
    stood(&mut app, 0.6);
    app.deed_press(Control::Answer(1));
    // A test may carry out nothing, and that is what is told.
    until(&mut app, |a| !a.voice_engine.is_active());
    assert_eq!(app.bar.prefs.ask_model_acts, Consent::Allowed);
    let steps = app.deed_steps();
    assert_eq!(steps.mark(), At::Failed);
    assert_eq!(steps.words(), crate::acts::OFF);
    assert_eq!(steps.key(), Some(&Key::Offer(STRONGER.into())));
    assert_eq!(app.island().state, State::Rest, "no card beside the line");
    assert!(!app.island().is_reply());
    assert_eq!(app.deeds.records.len(), 1);
    // A no is kept as well, and nothing else is asked or offered.
    app.bar.prefs.ask_model_acts = Consent::Unasked;
    ask(&mut app, "could you please get rid of Discord");
    until(&mut app, |a| a.deed_steps().asks());
    app.deed_answer(Some(0));
    until(&mut app, |a| !a.voice_engine.is_active());
    assert_eq!(app.bar.prefs.ask_model_acts, Consent::Refused);
    let steps = app.deed_steps();
    assert_eq!((steps.mark(), steps.key()), (At::Left, None));
    assert_eq!(app.deeds.records[0].how, How::Declined);
}
/// The list of what was done says what had left the PC for it.
#[test]
fn what_was_understood_here_never_left_the_pc() {
    let (_com, mut app) = shell();
    for (mode, known, sent) in [
        (VoiceMode::Cloud, Some(false), Sent::Nothing),
        (VoiceMode::Cloud, Some(true), Sent::Voice),
        (VoiceMode::Cloud, None, Sent::Words),
        (VoiceMode::Local, Some(true), Sent::Nothing),
        (VoiceMode::Local, None, Sent::Nothing),
    ] {
        app.bar.prefs.voice_mode = mode;
        if let Some(spoken) = known {
            app.deed_known(spoken)
        }
        app.deed_run(vec![doing("Opening Steam")]);
        done(&mut app, None);
        app.deed_run(vec![seen("Steam is open")]);
        app.deed_ran("Steam is open.".into(), Ended::Done);
        assert_eq!(app.deeds.records[0].sent, sent, "{known:?}");
        app.deed_over()
    }
}
#[test]
fn an_answer_still_comes_on_its_card() {
    let (_com, mut app) = shell();
    app.bar.prefs.voice_mode = VoiceMode::Cloud;
    app.bar.prefs.ask_model_acts = Consent::Allowed;
    // A line was up when it turned out to be an answer.
    app.deed_run(vec![doing("Finding the app")]);
    ask(&mut app, "what is Discord");
    until(&mut app, |a| a.island().is_reply());
    assert_eq!(app.island().state, State::Active);
    assert!(!app.deed_steps().shows());
}
