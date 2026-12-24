//! A run with a stand-in for everything around it: the model, the host that
//! carries out acts and the person. Nothing here touches the PC or a network.
use super::*;
use crate::http::{AskReply, SttRequest};
use platform_win::preferences::Preferences;
use std::sync::Mutex;

/// Gives the answer to each request, by its number and what was sent.
type Next = dyn Fn(usize, &Value) -> Result<Value, VoiceError> + Send + Sync;
pub(super) struct Model {
    next: Box<Next>,
    pub sent: Mutex<Vec<Value>>,
}
impl Model {
    pub fn new(
        next: impl Fn(usize, &Value) -> Result<Value, VoiceError> + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            next: Box::new(next),
            sent: Default::default(),
        })
    }
    /// One answer after another. The last is given again and again.
    pub fn list(answers: Vec<Value>) -> Arc<Self> {
        Self::new(move |n, _| Ok(answers[n.min(answers.len() - 1)].clone()))
    }
    pub fn requests(&self) -> usize {
        self.sent.lock().unwrap().len()
    }
}
impl Transport for Model {
    fn transcribe(&self, _: &SttRequest<'_>) -> Result<String, VoiceError> {
        unreachable!()
    }
    fn ask(&self, _: &AskRequest<'_>) -> Result<AskReply, VoiceError> {
        Ok(AskReply {
            text: "In plain words.".into(),
            sources: vec![],
        })
    }
    fn chat(
        &self,
        body: Value,
        _: u64,
        on: &mut dyn FnMut(Piece<'_>) -> bool,
    ) -> Result<Value, VoiceError> {
        let n = {
            let mut sent = self.sent.lock().unwrap();
            sent.push(body.clone());
            sent.len() - 1
        };
        let answer = (self.next)(n, &body)?;
        let name = "/choices/0/message/tool_calls/0/function/name";
        if let Some(name) = answer.pointer(name).and_then(Value::as_str) {
            on(Piece::Tool(name));
        }
        Ok(answer)
    }
}
pub(super) fn call(name: &str, arguments: &str) -> Value {
    json!({"choices":[{"message":{"role":"assistant","content":"","tool_calls":[
        {"id":"a","type":"function","function":{"name":name,"arguments":arguments}}]}}]})
}
fn words(text: &str) -> Value {
    json!({"choices":[{"message":{"role":"assistant","content":text,"tool_calls":[]}}]})
}

/// What a run did to the world around it.
#[derive(Default, Debug)]
pub(super) struct Seen {
    pub did: Vec<Act>,
    pub asked: Vec<String>,
    held: Vec<(u64, bool)>,
    shown: Vec<Vec<Line>>,
    kept: Vec<(Consenting, bool)>,
}

pub(super) type Host<'a> = &'a mut dyn FnMut(&Act) -> Outcome;
pub(super) type Person<'a> = &'a mut dyn FnMut(&str) -> Option<usize>;

pub(super) fn play(
    config: &PipelineConfig,
    said: &str,
    model: &Arc<Model>,
    (connectors, router): (bool, bool),
    host: Host<'_>,
    person: Person<'_>,
) -> (Result<Ran, VoiceError>, Seen) {
    let mut seen = Seen::default();
    let transport: Arc<dyn Transport> = model.clone();
    let request = AskRequest {
        memory: None,
        previous: config.previous.as_ref(),
        screen: &config.screen,
        model: &config.ask_model,
        prompt: said,
        web_search: false,
        private: true,
    };
    let ran = run(
        config,
        &request,
        said,
        &transport,
        connectors,
        router,
        &mut |event| match event {
            VoiceEvent::Act { act, reply, .. } => {
                let outcome = host(&act);
                seen.did.push(act);
                let _ = reply.send(outcome);
            }
            VoiceEvent::Held {
                held, yes, reply, ..
            } => {
                seen.held.push((held, yes));
                let _ = reply.send(done("It is done"));
            }
            VoiceEvent::Question { asks, reply, .. } => {
                let answer = person(&asks);
                seen.asked.push(asks);
                let _ = reply.send(answer);
            }
            VoiceEvent::ConfirmWrite { summary, reply, .. } => {
                let answer = person(&summary);
                seen.asked.push(summary);
                let _ = reply.send(answer == Some(0));
            }
            VoiceEvent::Run(lines) => seen.shown.push(lines),
            VoiceEvent::Consented { what, yes } => seen.kept.push((what, yes)),
            _ => {}
        },
    );
    (ran, seen)
}

/// Someone who allowed both, and has the default model.
pub(super) fn settings() -> PipelineConfig {
    PipelineConfig {
        acts: true,
        preferences: Preferences {
            voice_mode: VoiceMode::Cloud,
            ask_model_acts: Consent::Allowed,
            ask_inside_apps: Consent::Allowed,
            ..Default::default()
        },
        ..Default::default()
    }
}
pub(super) fn done(says: &str) -> Outcome {
    Outcome::Done {
        says: says.into(),
        undo: None,
    }
}
fn quit(app: &str) -> Act {
    Act::Quit {
        app: Some(app.into()),
        force: false,
    }
}
fn record(ran: Result<Ran, VoiceError>) -> Record {
    match ran {
        Ok(Ran::Record(record)) => record,
        other => panic!("no record but {other:?}"),
    }
}
const QUIT: (&str, &str) = ("app", r#"{"do":"quit","app":"Discord"}"#);
const LOUDER: (&str, &str) = (
    "level",
    r#"{"of":"pc","app":null,"change":"up","percent":null}"#,
);
const LOOK: (&str, &str) = ("look", r#"{"app":"Discord","find":null}"#);
fn simple(list: &[(&str, &str)]) -> Arc<Model> {
    Model::list(list.iter().map(|(n, a)| call(n, a)).collect())
}
fn nobody(asks: &str) -> Option<usize> {
    panic!("asked: {asks}")
}

#[test]
fn one_act_that_was_read_back_ends_the_run_with_sable_s_own_words() {
    let model = simple(&[QUIT]);
    let (ran, seen) = play(
        &settings(),
        "could you get rid of Discord completely",
        &model,
        (false, false),
        &mut |_| done("Discord is closed"),
        &mut nobody,
    );
    let record = record(ran);
    assert_eq!(record.says, "Discord is closed.");
    assert!(record.quiet && record.instead.is_none());
    assert_eq!(seen.did, [quit("Discord")]);
    // One request in all: nobody waits for a model to say that it is done.
    assert_eq!(model.requests(), 1);
    // The first line stands there as soon as the name of the tool does.
    assert_eq!(seen.shown[0][0].says, "Finding the app");
    assert_eq!(seen.shown[0][0].at, At::Doing);
    assert_eq!(seen.shown.last().unwrap()[0].at, At::Seen);
}

#[test]
fn two_things_take_two_requests_and_a_title_never_reaches_the_model() {
    let model = simple(&[QUIT, LOUDER]);
    let (ran, seen) = play(
        &settings(),
        "quit Discord and make it louder",
        &model,
        (false, false),
        &mut |act| match act {
            Act::Quit { .. } => done("Closed “Private talk with Anna”"),
            _ => done("Volume 60%"),
        },
        &mut nobody,
    );
    assert_eq!(
        record(ran).says,
        "Closed “Private talk with Anna”. Volume 60%."
    );
    assert_eq!((seen.did.len(), model.requests()), (2, 2));
    assert!(!model.sent.lock().unwrap()[1].to_string().contains("Anna"));
}

#[test]
fn what_is_done_is_not_done_a_second_time() {
    const NOTE: (&str, &str) = ("notes", r#"{"do":"note","text":"Milk","when":null}"#);
    const SKIP: (&str, &str) = ("media", r#"{"player":null,"key":"next","seconds":null}"#);
    for (said, calls, want) in [
        // It goes on with the rest, and it ends where it only repeats.
        (
            "note down milk and skip this song",
            vec![NOTE, NOTE, SKIP],
            2,
        ),
        ("note down milk and skip this song", vec![NOTE], 1),
        // Two songs are two.
        ("skip this song and then one more", vec![SKIP, SKIP], 2),
    ] {
        let (ran, seen) = play(
            &settings(),
            said,
            &simple(&calls),
            (false, false),
            &mut |_| done("Did it"),
            &mut nobody,
        );
        assert_eq!(seen.did.len(), want, "{calls:?}");
        assert!(record(ran).instead.is_none());
    }
}

#[test]
fn leave_is_asked_once_and_a_no_does_nothing() {
    let mut config = settings();
    config.preferences.ask_model_acts = Consent::Unasked;
    let said = "quit Discord and make it louder";
    let go = |answer: Option<usize>| {
        let model = simple(&[QUIT, LOUDER]);
        play(
            &config,
            said,
            &model,
            (false, false),
            &mut |_| done("Did it"),
            &mut |_| answer,
        )
    };
    let (_, seen) = go(Some(0));
    assert_eq!((seen.did.len(), seen.asked.len()), (2, 1));
    assert_eq!(seen.kept, [(Consenting::Acts, true)]);
    let (ran, seen) = go(Some(1));
    assert!(seen.did.is_empty() && !record(ran).quiet);
    assert_eq!(seen.kept, [(Consenting::Acts, false)]);
    // Whoever was not there did not decide anything.
    let (_, seen) = go(None);
    assert!(seen.did.is_empty() && seen.kept.is_empty());
    // The inside of apps is a question of its own.
    let mut config = settings();
    config.preferences.ask_inside_apps = Consent::Unasked;
    let (_, seen) = play(
        &config,
        "read Discord",
        &simple(&[LOOK]),
        (false, false),
        &mut |_| panic!("looked without leave"),
        &mut |_| Some(1),
    );
    assert_eq!(seen.kept, [(Consenting::InsideApps, false)]);
    // Where that was refused, the model does not even know of it.
    config.preferences.ask_inside_apps = Consent::Refused;
    let model = simple(&[QUIT]);
    let _ = play(
        &config,
        "quit Discord",
        &model,
        (false, false),
        &mut |_| done("Did it"),
        &mut nobody,
    );
    let tools = model.sent.lock().unwrap()[0]["tools"].to_string();
    assert!(!tools.contains("\"look\"") && !tools.contains("\"work\""));
}

#[test]
fn what_could_not_be_seen_is_never_tried_again() {
    let model = simple(&[QUIT]);
    let (ran, seen) = play(
        &settings(),
        "quit Discord and make it louder",
        &model,
        (false, false),
        &mut |_| Outcome::Unseen {
            says: "Discord may still be open".into(),
        },
        &mut nobody,
    );
    assert_eq!(seen.did.len(), 1);
    let record = record(ran);
    assert!(record.says.starts_with("Discord may still be open.") && !record.quiet);
    assert_eq!(record.lines[0].at, At::Unseen);
}

#[test]
fn an_error_goes_back_and_the_same_one_twice_ends_the_run() {
    let model = simple(&[
        ("app", r#"{"do":"quit","app":"Discord","force":true}"#),
        QUIT,
    ]);
    let (ran, seen) = play(
        &settings(),
        "quit Discord",
        &model,
        (false, false),
        &mut |_| done("Discord is closed"),
        &mut nobody,
    );
    // Force never comes from a model. Without it the act is done.
    assert_eq!(seen.did, [quit("Discord")]);
    assert_eq!(record(ran).says, "Discord is closed.");
    let back = model.sent.lock().unwrap()[1]["messages"].to_string();
    assert!(back.contains("force"));

    let model = simple(&[QUIT]);
    let (ran, seen) = play(
        &settings(),
        "quit Discord",
        &model,
        (false, false),
        &mut |_| Outcome::Not {
            says: "Discord is not running".into(),
            offer: None,
        },
        &mut nobody,
    );
    assert_eq!((seen.did.len(), model.requests()), (2, 2));
    let record = record(ran);
    assert_eq!(record.says, "Discord is not running.");
    assert_eq!(
        record.instead,
        Some(Instead::Stronger {
            words: "quit Discord".into(),
            model: STRONGER.into()
        })
    );
}

#[test]
fn a_stronger_model_is_offered_only_where_there_is_one() {
    let go = |config: &PipelineConfig, offer: Option<Offer>| {
        let (ran, _) = play(
            config,
            "quit Discord",
            &simple(&[QUIT]),
            (false, false),
            &mut |_| Outcome::Not {
                says: "No".into(),
                offer: offer.clone(),
            },
            &mut nobody,
        );
        record(ran).instead
    };
    let mut config = settings();
    config.ask_model = STRONGER.into();
    assert_eq!(go(&config, None), None);
    let mut config = settings();
    config.preferences.voice_mode = VoiceMode::Local;
    assert_eq!(go(&config, None), None);
    // What the host found is nearer.
    let near = Offer {
        label: "Open Task Manager".into(),
        act: Box::new(Act::Open {
            app: "Task Manager".into(),
        }),
    };
    assert_eq!(
        go(&settings(), Some(near.clone())),
        Some(Instead::Act(near))
    );
}

#[test]
fn a_choice_and_a_confirmation_are_the_person_s_and_not_the_model_s() {
    let model = simple(&[QUIT]);
    let (ran, seen) = play(
        &settings(),
        "quit Discord",
        &model,
        (false, false),
        &mut |act| match act {
            Act::Quit { app: Some(app), .. } if app == "Discord" => Outcome::Which {
                asks: "Which Discord?".into(),
                answers: vec!["Discord".into(), "Discord PTB".into()],
            },
            _ => Outcome::Confirm {
                asks: "Quit Discord PTB with an unsent message?".into(),
                yes: "Quit".into(),
                no: "Keep".into(),
                held: 7,
            },
        },
        &mut |asks| Some(usize::from(asks.starts_with("Which"))),
    );
    assert_eq!(seen.did, [quit("Discord"), quit("Discord PTB")]);
    assert_eq!(seen.held, [(7, true)]);
    assert_eq!(
        (record(ran).says.as_str(), model.requests()),
        ("It is done.", 1)
    );
    // A no is told to the host as well, and nothing is claimed.
    let (ran, seen) = play(
        &settings(),
        "restart the computer",
        &simple(&[("power", r#"{"do":"restart"}"#)]),
        (false, false),
        &mut |_| Outcome::Confirm {
            asks: "Restart?".into(),
            yes: "Restart".into(),
            no: "Not now".into(),
            held: 8,
        },
        &mut |_| Some(1),
    );
    assert_eq!((seen.held, seen.asked.len()), (vec![(8, false)], 1));
    let record = record(ran);
    assert_eq!(record.says, "Left as it is.");
    assert!(record.instead.is_none());
}

#[test]
fn what_the_person_did_not_name_is_asked_with_its_exact_name() {
    let go = |answer| {
        play(
            &settings(),
            "I want to play a game",
            &simple(&[("app", r#"{"do":"open","app":"Steam"}"#)]),
            (false, false),
            &mut |_| done("Steam is open"),
            &mut |_| answer,
        )
    };
    let (_, seen) = go(Some(1));
    assert_eq!(seen.asked, ["Open Steam?"]);
    assert!(seen.did.is_empty());
    assert_eq!(go(Some(0)).1.did.len(), 1);
}

#[test]
fn a_stop_ends_it_before_the_next_request_and_the_next_act() {
    let config = settings();
    config.stop.stop();
    let model = simple(&[QUIT]);
    let (ran, seen) = play(
        &config,
        "quit Discord",
        &model,
        (false, false),
        &mut |_| panic!(),
        &mut nobody,
    );
    assert_eq!((model.requests(), seen.did.len()), (0, 0));
    assert_eq!(record(ran).says, "Stopped.");
    // In the middle: the first is told, the second never starts.
    let config = settings();
    let stop = config.stop.clone();
    let model = simple(&[QUIT, LOUDER]);
    let (ran, seen) = play(
        &config,
        "quit Discord and make it louder",
        &model,
        (false, false),
        &mut |_| {
            stop.stop();
            done("Discord is closed")
        },
        &mut nobody,
    );
    assert_eq!((model.requests(), seen.did.len()), (1, 1));
    let record = record(ran);
    assert_eq!(record.says, "Discord is closed. Stopped.");
    assert!(record.instead.is_none());
}

#[test]
fn what_a_model_claims_is_never_shown_as_done() {
    for (said, claim) in [
        ("quit Discord", "Done! I closed Discord for you."),
        ("beende Discord", "Erledigt, ich habe Discord geschlossen."),
        ("ferme Discord", "C'est fait, Discord a été fermé."),
        ("Discordを終了して", "Discordを終了しました。"),
        ("open the garage", "I have opened the garage."),
    ] {
        let model = Model::list(vec![words(claim)]);
        let (ran, seen) = play(
            &settings(),
            said,
            &model,
            (false, false),
            &mut |_| panic!(),
            &mut nobody,
        );
        let record = record(ran);
        assert_eq!(record.says, "Nothing was changed on this PC.", "{said}");
        assert!(seen.did.is_empty() && !record.quiet && record.instead.is_some());
    }
    // Nor after something was done.
    let model = Model::list(vec![
        call(QUIT.0, QUIT.1),
        words("I closed Discord and turned the volume up."),
    ]);
    let (ran, _) = play(
        &settings(),
        "quit Discord and make it louder",
        &model,
        (false, false),
        &mut |_| done("Discord is closed"),
        &mut nobody,
    );
    assert_eq!(record(ran).says, "Discord is closed.");
    // And "done" without a single act is nothing.
    let (ran, _) = play(
        &settings(),
        "quit Discord",
        &simple(&[("finish", r#"{"outcome":"done"}"#)]),
        (false, false),
        &mut |_| panic!(),
        &mut nobody,
    );
    assert_eq!(record(ran).says, "Nothing was changed on this PC.");
}

#[test]
fn a_question_is_answered_in_words_or_by_the_web() {
    let model = Model::list(vec![words("Paris.")]);
    let (ran, _) = play(
        &settings(),
        "the capital of France please",
        &model,
        (false, false),
        &mut |_| panic!(),
        &mut nobody,
    );
    assert!(matches!(ran, Ok(Ran::Routed(Routed::Answer(a))) if a.text == "Paris."));
    let model = simple(&[(http::ROUTER_TOOL, r#"{"mode":"search"}"#)]);
    let (ran, _) = play(
        &settings(),
        "the weather in Oslo please",
        &model,
        (false, true),
        &mut |_| panic!(),
        &mut nobody,
    );
    assert_eq!(ran, Ok(Ran::Routed(Routed::Web(WebNeed::Search))));
}

#[test]
fn where_no_host_takes_the_tools_an_act_says_so_and_a_question_is_answered() {
    let go = |said: &str| {
        let model = Model::new(|_, _| Err(VoiceError::NoHost { private: true }));
        play(
            &settings(),
            said,
            &model,
            (false, false),
            &mut |_| panic!(),
            &mut nobody,
        )
        .0
    };
    assert_eq!(
        go("quit Discord"),
        Err(VoiceError::NoHost { private: true })
    );
    assert!(matches!(
        go("the capital of France please"),
        Ok(Ran::Routed(Routed::Answer(_)))
    ));
}

#[test]
fn a_request_opens_the_same_way_every_time_and_tells_no_name_of_a_window() {
    let mut config = settings();
    config.screen.state = crate::context::ScreenContextState::Active;
    config.screen.app = "Spotify".into();
    config.screen.selection = "a private line".into();
    let sent = |said: &str| {
        let model = simple(&[QUIT]);
        let _ = play(
            &config,
            said,
            &model,
            (false, false),
            &mut |_| done("Did it"),
            &mut |_| Some(0),
        );
        let sent = model.sent.lock().unwrap()[0].clone();
        sent
    };
    let (one, two) = (sent("quit Discord"), sent("make this one louder"));
    assert_eq!(one["messages"][0], two["messages"][0]);
    assert_eq!(one["tools"], two["tools"]);
    assert_ne!(one["session_id"], two["session_id"]);
    let last =
        |body: &Value| body["messages"].as_array().unwrap().last().unwrap()["content"].clone();
    assert!(last(&one).as_str().unwrap().starts_with("Today is "));
    // What is in front is told by its kind, and only where they point at it.
    assert!(!last(&one).to_string().contains("In front"));
    assert!(last(&two).to_string().contains("In front: a music player."));
    for body in [&one, &two] {
        let text = body.to_string();
        assert!(!text.contains("Spotify") && !text.contains("private line"));
        assert_eq!(body["reasoning"]["effort"], "none");
        assert_eq!(body["provider"]["zdr"], true);
        for absent in ["parallel_tool_calls", "tool_choice", "stream_options"] {
            assert!(body.get(absent).is_none());
        }
    }
    let rules = one["messages"][0]["content"].as_str().unwrap();
    assert!(rules.chars().count() < 1_600, "{}", rules.chars().count());
}

#[test]
fn it_thinks_a_little_once_it_works_in_a_window() {
    let work = r#"{"view":1,"steps":[{"on":1,"do":"press","text":null,"then":null}],"last":true}"#;
    let model = simple(&[LOOK, ("work", work)]);
    let (ran, seen) = play(
        &settings(),
        "press mute in Discord",
        &model,
        (false, false),
        &mut |act| match act {
            Act::Look { .. } => Outcome::Read {
                text: "1 button \"Mute\" off".into(),
            },
            _ => done("Mute is on"),
        },
        &mut nobody,
    );
    assert_eq!(
        (record(ran).says.as_str(), seen.did.len()),
        ("Mute is on.", 2)
    );
    let sent = model.sent.lock().unwrap();
    assert_eq!(sent[0]["reasoning"]["effort"], "none");
    assert_eq!(sent[1]["reasoning"]["effort"], "low");
    assert!(sent[1]["max_tokens"].as_u64() > sent[0]["max_tokens"].as_u64());
}

#[test]
fn it_ends_by_itself_after_eight_answers() {
    // Another act each time, so that nothing repeats.
    let model = Model::new(|n, _| {
        Ok(call(
            "level",
            &format!(r#"{{"of":"pc","app":null,"change":"set","percent":{n}}}"#),
        ))
    });
    let (ran, seen) = play(
        &settings(),
        "louder, louder, louder, louder, louder, louder, louder, louder, louder, louder",
        &model,
        (false, false),
        &mut |_| done("Louder"),
        &mut nobody,
    );
    assert_eq!((model.requests(), seen.did.len()), (8, 8));
    assert!(record(ran)
        .says
        .ends_with("I stopped, because it took too long."));
}

#[test]
fn a_secret_is_never_asked_for() {
    for question in [
        "What is your Windows password?",
        "Wie lautet dein Passwort?",
        "Which credit card should I use?",
        "Please tell me the verification code",
    ] {
        let model = simple(&[(
            "ask_person",
            &json!({"question":question,"answers":[]}).to_string(),
        )]);
        let (ran, seen) = play(
            &settings(),
            "sign me in to the shop",
            &model,
            (false, false),
            &mut |_| panic!(),
            &mut nobody,
        );
        assert!(seen.asked.is_empty());
        assert!(!record(ran).says.contains(question));
    }
}

#[test]
fn a_request_is_counted_and_told_from_a_question() {
    for (said, want) in [
        ("quit Discord", 1),
        ("quit Discord and turn it down", 2),
        ("quit Discord, open Spotify and play some jazz", 3),
        ("beende Discord und mach leiser", 2),
        ("Discordを終了して、音量を下げて", 2),
        ("please quit Discord", 1),
    ] {
        assert!(parts(said) >= want, "{said}: {}", parts(said));
    }
    assert_eq!(parts("could you get rid of Discord completely"), 1);
    for (said, screen, want) in [
        ("could you get rid of Discord completely", true, true),
        ("my eyes hurt", false, true),
        ("what is the capital of France", false, false),
        ("why is the sky blue", false, false),
        ("how do I mute Discord", false, false),
        ("translate good morning into French", false, false),
        ("wie spät ist es in Tokio", false, false),
        ("shorten this", true, false),
        ("make this shorter", true, false),
        ("turn this down", true, true),
        ("Discordを終了して", true, true),
        ("どうやってDiscordを終了しますか", false, false),
    ] {
        assert_eq!(fits(said, screen), want, "{said}");
    }
}
