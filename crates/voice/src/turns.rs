//! The one loop for a question whose model may call tools: acts on this PC,
//! connectors and the hand-off to the web. It asks, runs what was called,
//! sends back what came of it and asks again.
//!
//! An error of a tool goes back to the model and ends nothing. What ends a
//! run is an answer in words, a tool that says so, the stop, or a limit.
use crate::{
    acts::Stop,
    http::{Piece, Transport, VoiceError},
    pipeline::spawn_worker,
};
use serde_json::{json, Value};
use std::{
    cell::Cell,
    sync::{
        mpsc::{self, RecvTimeoutError},
        Arc,
    },
    time::{Duration, Instant},
};

/// How often a wait looks at the stop.
pub(crate) const TICK: Duration = Duration::from_millis(40);
/// One answer of a model gets no more than this of a run's time.
const ONE_ANSWER: Duration = Duration::from_secs(30);

pub struct Limit {
    pub time: Duration,
    pub answers: u32,
    /// The last answer is asked for without tools, so that it is in words.
    pub last_in_words: bool,
    /// Several calls of one answer are all run, in their order. Otherwise the
    /// first is, and the others are told to wait.
    pub many: bool,
}

/// The time of a run. What a person takes to decide is not counted.
pub struct Clock {
    start: Instant,
    time: Duration,
    held: Cell<Duration>,
}
impl Clock {
    pub(crate) fn new(time: Duration) -> Self {
        Self {
            start: Instant::now(),
            time,
            held: Cell::default(),
        }
    }
    pub fn hold<T>(&self, wait: impl FnOnce() -> T) -> T {
        let from = Instant::now();
        let result = wait();
        self.held.set(self.held.get() + from.elapsed());
        result
    }
    fn left(&self) -> Option<Duration> {
        (self.time + self.held.get())
            .checked_sub(self.start.elapsed())
            .filter(|t| !t.is_zero())
    }
}

/// What one call led to.
pub enum Next<T> {
    /// Goes back to the model as the result.
    Back(String),
    /// Goes back as well. The same call that fails a second time ends the run.
    Failed(String),
    End(T),
}

pub enum End<T> {
    /// The model answered in words. This is its whole reply.
    Said(Value),
    Ended(T),
    Stopped,
    /// Out of time, or out of answers.
    Limit,
    /// The same call failed twice.
    Stuck,
}

/// Whoever owns the tools of a run.
pub trait Tools {
    type End;
    /// The next request, before it goes out.
    fn before(&mut self, _body: &mut Value) {}
    /// A piece of an answer that is still being written.
    fn hear(&mut self, _piece: Piece<'_>) {}
    /// The whole answer, before any of its calls is run.
    fn glance(&mut self, _message: &Value) -> Option<Self::End> {
        None
    }
    fn call(&mut self, name: &str, arguments: &str, clock: &Clock) -> Next<Self::End>;
}

pub fn run<T: Tools>(
    transport: &Arc<dyn Transport>,
    mut body: Value,
    limit: &Limit,
    stop: &Stop,
    tools: &mut T,
) -> Result<End<T::End>, VoiceError> {
    let clock = Clock::new(limit.time);
    let mut failed: Vec<(String, String)> = Vec::new();
    for answer in 1..=limit.answers {
        if stop.stopped() {
            return Ok(End::Stopped);
        }
        let Some(left) = clock.left() else {
            return Ok(End::Limit);
        };
        let last = limit.last_in_words && answer == limit.answers;
        if last {
            if let Some(map) = body.as_object_mut() {
                map.remove("tools");
            }
        }
        tools.before(&mut body);
        let reply = match ask(transport, body.clone(), left.min(ONE_ANSWER), stop, tools)? {
            Some(reply) => reply,
            None if stop.stopped() => return Ok(End::Stopped),
            None => return Ok(End::Limit),
        };
        let choice = &reply["choices"][0];
        let Some(calls) = choice["message"]["tool_calls"]
            .as_array()
            .filter(|calls| !calls.is_empty())
        else {
            return Ok(End::Said(reply));
        };
        if let Some(end) = tools.glance(&choice["message"]) {
            return Ok(End::Ended(end));
        }
        // A call that was cut off is no call, and none was offered at last.
        if last
            || calls.len() > 8
            || matches!(
                choice["finish_reason"].as_str(),
                Some("length" | "content_filter")
            )
        {
            return Ok(End::Limit);
        }
        let mut heard = Vec::new();
        let mut results = Vec::new();
        for (i, call) in calls.iter().enumerate() {
            let text = |path: &str| call.pointer(path).and_then(Value::as_str);
            let name = text("/function/name").unwrap_or_default();
            let arguments = text("/function/arguments").unwrap_or_default();
            let id = text("/id")
                .filter(|id| !id.is_empty())
                .map_or_else(|| format!("call_{answer}_{i}"), str::to_owned);
            // Some hosts refuse a history with arguments that are not JSON.
            let kept = if serde_json::from_str::<Value>(arguments).is_ok() {
                arguments
            } else {
                "{}"
            };
            heard
                .push(json!({"id":id,"type":"function","function":{"name":name,"arguments":kept}}));
            let result = if i > 0 && !limit.many {
                "Not run. Call one tool at a time, and again if it is still needed.".to_owned()
            } else {
                if stop.stopped() {
                    return Ok(End::Stopped);
                }
                if clock.left().is_none() {
                    return Ok(End::Limit);
                }
                match tools.call(name, arguments, &clock) {
                    Next::End(end) => return Ok(End::Ended(end)),
                    Next::Back(text) => text,
                    Next::Failed(text) => {
                        let same = (name.to_owned(), arguments.to_owned());
                        if failed.contains(&same) {
                            return Ok(End::Stuck);
                        }
                        failed.push(same);
                        text
                    }
                }
            };
            results.push(json!({"role":"tool","tool_call_id":id,"content":result}));
        }
        let message = &choice["message"];
        let mut turn = json!({"role":"assistant","content":message["content"],"tool_calls":heard});
        if message["reasoning_details"].is_array() {
            turn["reasoning_details"] = message["reasoning_details"].clone();
        }
        if let Some(messages) = body["messages"].as_array_mut() {
            messages.push(turn);
            messages.extend(results);
        }
    }
    Ok(End::Limit)
}

/// One answer. The request runs on a thread of its own, so that a stop ends
/// the wait at once even while the server says nothing. The thread ends with
/// the next byte, or with the server's silence, and nobody waits for it.
/// `None` where it was stopped or took too long.
fn ask<T: Tools>(
    transport: &Arc<dyn Transport>,
    body: Value,
    patience: Duration,
    stop: &Stop,
    tools: &mut T,
) -> Result<Option<Value>, VoiceError> {
    enum Part {
        Tool(String),
        Text(String),
        End(Result<Value, VoiceError>),
    }
    let (tx, rx) = mpsc::channel();
    let (transport, stopped) = (transport.clone(), stop.clone());
    let until = Instant::now() + patience;
    spawn_worker("sable-ask-turn", move || {
        let reply = transport.chat(body, patience.as_secs().max(1), &mut |piece| {
            let part = match piece {
                Piece::Tool(name) => Part::Tool(name.to_owned()),
                Piece::Text(text) => Part::Text(text.to_owned()),
            };
            !stopped.stopped() && tx.send(part).is_ok()
        });
        let _ = tx.send(Part::End(reply));
    });
    loop {
        match rx.recv_timeout(TICK) {
            Ok(Part::Tool(name)) => tools.hear(Piece::Tool(&name)),
            Ok(Part::Text(text)) => tools.hear(Piece::Text(&text)),
            Ok(Part::End(_)) if stop.stopped() => return Ok(None),
            Ok(Part::End(reply)) => return reply.map(Some),
            Err(RecvTimeoutError::Disconnected) => {
                return Err(VoiceError::Local("The answer ended unexpectedly".into()))
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if stop.stopped() || Instant::now() > until {
            return Ok(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::{AskReply, AskRequest, SttRequest};
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    };

    /// Answers from a list, one after another, and keeps what it was sent.
    struct Script {
        answers: Vec<Value>,
        sent: Mutex<Vec<Value>>,
        slow: Duration,
    }
    impl Script {
        fn new(answers: Vec<Value>) -> Arc<Self> {
            Arc::new(Self {
                answers,
                sent: Default::default(),
                slow: Duration::ZERO,
            })
        }
    }
    impl Transport for Script {
        fn transcribe(&self, _: &SttRequest<'_>) -> Result<String, VoiceError> {
            unreachable!()
        }
        fn ask(&self, _: &AskRequest<'_>) -> Result<AskReply, VoiceError> {
            unreachable!()
        }
        fn complete(&self, body: Value, _: &mut dyn FnMut(&str)) -> Result<Value, VoiceError> {
            std::thread::sleep(self.slow);
            let mut sent = self.sent.lock().unwrap();
            sent.push(body);
            Ok(self.answers[(sent.len() - 1).min(self.answers.len() - 1)].clone())
        }
    }
    fn calls(list: &[(&str, &str)]) -> Value {
        let calls: Vec<_> = list
            .iter()
            .map(|(name, args)| json!({"id":"","function":{"name":name,"arguments":args}}))
            .collect();
        json!({"choices":[{"message":{"role":"assistant","content":"","tool_calls":calls}}]})
    }
    fn words(text: &str) -> Value {
        json!({"choices":[{"message":{"role":"assistant","content":text,"tool_calls":[]}}]})
    }
    /// "fine" works, "end" ends, everything else fails.
    #[derive(Default)]
    struct Desk(Vec<String>);
    impl Tools for Desk {
        type End = &'static str;
        fn call(&mut self, name: &str, arguments: &str, _: &Clock) -> Next<Self::End> {
            self.0.push(format!("{name}{arguments}"));
            match name {
                "fine" => Next::Back("done".into()),
                "end" => Next::End("over"),
                _ => Next::Failed(format!("{name} is not possible")),
            }
        }
    }
    fn limit() -> Limit {
        Limit {
            time: Duration::from_secs(60),
            answers: 8,
            last_in_words: false,
            many: false,
        }
    }
    fn go(script: &Arc<Script>, limit: &Limit, stop: &Stop) -> (End<&'static str>, Vec<String>) {
        let transport: Arc<dyn Transport> = script.clone();
        let mut desk = Desk::default();
        let body = json!({"messages":[{"role":"user","content":"x"}],"tools":[1]});
        let end = run(&transport, body, limit, stop, &mut desk).unwrap();
        (end, desk.0)
    }

    #[test]
    fn an_error_goes_back_as_a_result_and_ends_nothing() {
        let script = Script::new(vec![
            calls(&[("bad", "{\"a\":1}")]),
            calls(&[("fine", "not json")]),
            words("All right."),
        ]);
        let (end, ran) = go(&script, &limit(), &Stop::default());
        assert!(
            matches!(end, End::Said(v) if v["choices"][0]["message"]["content"] == "All right.")
        );
        assert_eq!(ran, ["bad{\"a\":1}", "finenot json"]);
        let sent = script.sent.lock().unwrap();
        let second = sent[1]["messages"].as_array().unwrap();
        assert_eq!(second[2]["role"], "tool");
        assert_eq!(second[2]["content"], "bad is not possible");
        // A server that gives no id still gets a matching pair.
        assert_eq!(second[1]["tool_calls"][0]["id"], second[2]["tool_call_id"]);
        assert_ne!(second[2]["tool_call_id"], "");
        let third = sent[2]["messages"].as_array().unwrap();
        assert_eq!(third[3]["tool_calls"][0]["function"]["arguments"], "{}");
    }

    #[test]
    fn the_same_failure_twice_ends_the_run_and_another_one_does_not() {
        let script = Script::new(vec![calls(&[("bad", "{}")])]);
        let (end, ran) = go(&script, &limit(), &Stop::default());
        assert!(matches!(end, End::Stuck));
        assert_eq!(ran.len(), 2);
        let script = Script::new(vec![
            calls(&[("bad", "{}")]),
            calls(&[("bad", "{\"b\":2}")]),
            calls(&[("end", "{}")]),
        ]);
        assert!(matches!(
            go(&script, &limit(), &Stop::default()).0,
            End::Ended("over")
        ));
    }

    #[test]
    fn a_run_has_eight_answers_and_its_time_and_the_last_may_be_in_words() {
        let script = Script::new(vec![calls(&[("fine", "{}")])]);
        let (end, ran) = go(&script, &limit(), &Stop::default());
        assert!(matches!(end, End::Limit));
        assert_eq!((ran.len(), script.sent.lock().unwrap().len()), (8, 8));
        assert!(script
            .sent
            .lock()
            .unwrap()
            .iter()
            .all(|b| b.get("tools").is_some()));
        let script = Script::new(vec![calls(&[("fine", "{}")])]);
        go(
            &script,
            &Limit {
                last_in_words: true,
                ..limit()
            },
            &Stop::default(),
        );
        let sent = script.sent.lock().unwrap();
        assert!(sent[6].get("tools").is_some() && sent[7].get("tools").is_none());
        // Time ends it as well, in the middle of an answer.
        let script = Arc::new(Script {
            slow: Duration::from_secs(5),
            ..Arc::into_inner(Script::new(vec![words("late")])).unwrap()
        });
        let start = Instant::now();
        let short = Limit {
            time: Duration::from_millis(150),
            ..limit()
        };
        assert!(matches!(
            go(&script, &short, &Stop::default()).0,
            End::Limit
        ));
        assert!(start.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn a_person_who_decides_costs_a_run_no_time() {
        let clock = Clock::new(Duration::from_millis(200));
        clock.hold(|| std::thread::sleep(Duration::from_millis(300)));
        assert!(clock.left().is_some());
        std::thread::sleep(Duration::from_millis(300));
        assert!(clock.left().is_none());
    }

    #[test]
    fn a_stop_is_seen_before_a_request_before_a_call_and_during_an_answer() {
        let stop = Stop::default();
        stop.stop();
        let script = Script::new(vec![words("never")]);
        assert!(matches!(go(&script, &limit(), &stop).0, End::Stopped));
        assert!(script.sent.lock().unwrap().is_empty());

        // The first call sets it, so the second of the same answer never runs.
        struct Halts(Stop, usize);
        impl Tools for Halts {
            type End = ();
            fn call(&mut self, _: &str, _: &str, _: &Clock) -> Next<()> {
                self.1 += 1;
                self.0.stop();
                Next::Back("done".into())
            }
        }
        let stop = Stop::default();
        let transport: Arc<dyn Transport> =
            Script::new(vec![calls(&[("fine", "{}"), ("fine", "{}")])]);
        let mut halts = Halts(stop.clone(), 0);
        let many = Limit {
            many: true,
            ..limit()
        };
        let end = run(&transport, json!({"messages":[]}), &many, &stop, &mut halts);
        assert!(matches!(end, Ok(End::Stopped)) && halts.1 == 1);

        // A server that says nothing for five seconds holds nobody up.
        let script = Arc::new(Script {
            slow: Duration::from_secs(5),
            ..Arc::into_inner(Script::new(vec![words("late")])).unwrap()
        });
        let stop = Stop::default();
        let bell = stop.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            bell.stop()
        });
        let start = Instant::now();
        assert!(matches!(go(&script, &limit(), &stop).0, End::Stopped));
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn one_call_at_a_time_unless_the_tools_allow_more() {
        let two = || {
            Script::new(vec![
                calls(&[("fine", "1"), ("fine", "2")]),
                calls(&[("end", "{}")]),
            ])
        };
        let script = two();
        assert_eq!(go(&script, &limit(), &Stop::default()).1.len(), 2);
        let second = script.sent.lock().unwrap()[1]["messages"].clone();
        assert_eq!(second[1]["tool_calls"].as_array().unwrap().len(), 2);
        assert!(second[3]["content"].as_str().unwrap().contains("Not run"));
        let many = Limit {
            many: true,
            ..limit()
        };
        assert_eq!(go(&two(), &many, &Stop::default()).1.len(), 3);
    }

    #[test]
    fn the_name_of_a_tool_is_heard_before_its_arguments_are_whole() {
        struct Streams(AtomicUsize);
        impl Transport for Streams {
            fn transcribe(&self, _: &SttRequest<'_>) -> Result<String, VoiceError> {
                unreachable!()
            }
            fn ask(&self, _: &AskRequest<'_>) -> Result<AskReply, VoiceError> {
                unreachable!()
            }
            fn chat(
                &self,
                _: Value,
                _: u64,
                on: &mut dyn FnMut(Piece<'_>) -> bool,
            ) -> Result<Value, VoiceError> {
                self.0.fetch_add(1, Ordering::SeqCst);
                assert!(on(Piece::Tool("end")));
                Ok(calls(&[("end", "{}")]))
            }
        }
        #[derive(Default)]
        struct Ear(Vec<String>);
        impl Tools for Ear {
            type End = ();
            fn hear(&mut self, piece: Piece<'_>) {
                self.0.push(format!("{piece:?}"))
            }
            fn call(&mut self, name: &str, _: &str, _: &Clock) -> Next<()> {
                self.0.push(name.into());
                Next::End(())
            }
        }
        let transport: Arc<dyn Transport> = Arc::new(Streams(AtomicUsize::new(0)));
        let mut ear = Ear::default();
        let end = run(
            &transport,
            json!({"messages":[]}),
            &limit(),
            &Stop::default(),
            &mut ear,
        );
        assert!(matches!(end, Ok(End::Ended(()))));
        assert_eq!(ear.0, ["Tool(\"end\")", "end"]);
    }
}
