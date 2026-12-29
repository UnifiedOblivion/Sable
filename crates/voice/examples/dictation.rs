//! Synthetic cleanup only. Never reads settings, microphones, windows or files
//! other than the explicit fixtures, output and spend ledger.
//! See docs/dictation-comparison.md for the opt-in baseline and replay.
use platform_win::preferences::{CleanupStrength, CleanupStyle, VoiceMode};
use serde_json::{json, Value};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::windows::fs::OpenOptionsExt,
    sync::{atomic::AtomicBool, Mutex},
    time::{Duration, Instant},
};
use voice::{
    context::{AppStyle, ScreenContextState},
    http::{
        self, AskReply, AskRequest, CleanupRequest, SttRequest, Transport, VoiceError,
        WinHttpTransport,
    },
    pipeline::{self, PipelineConfig, Writing},
};

const MODEL: &str = "deepseek/deepseek-v4.1-flash-1214";
const CAP: f64 = 0.1257;

struct Meter {
    file: File,
    spent: f64,
}

impl Meter {
    fn open(path: &str) -> Self {
        let mut file = OpenOptions::new()
            .read(true)
            .append(true)
            .create(true)
            .share_mode(1)
            .open(path)
            .unwrap();
        let mut log = String::new();
        file.read_to_string(&mut log).unwrap();
        let spent = log.lines().last().map_or(0., |line| {
            line.split_whitespace().next().unwrap().parse().unwrap()
        });
        Self { file, spent }
    }

    fn record(&mut self, amount: f64, note: &str) {
        self.spent += amount;
        writeln!(self.file, "{:.12} {amount:+.12} {note}", self.spent).unwrap();
        self.file.sync_data().unwrap();
    }
}

struct Run {
    meter: Option<Meter>,
    calls: Vec<Value>,
    replay: Vec<Value>,
}

struct Recorder(Mutex<Run>);

impl Recorder {
    fn send(&self, body: Value, limit: Duration, edit: bool) -> Result<Value, VoiceError> {
        let mut run = self.0.lock().unwrap();
        let index = run.calls.len();
        let concern = body["messages"][1]["content"]
            .as_str()
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .and_then(|v| v.get("concern").cloned());
        if run.meter.is_none() || index < run.replay.len() {
            let mut call = run.replay.get(index).cloned().ok_or(VoiceError::NoKey)?;
            if let Some(item) = concern {
                call["concern"] = item;
            }
            let reply = call["response"].clone();
            run.calls.push(call);
            return if reply.is_null() {
                Err(VoiceError::NoKey)
            } else {
                Ok(reply)
            };
        }
        let meter = run.meter.as_mut().unwrap();
        assert_eq!(body["model"], MODEL);
        assert_eq!(body["reasoning"]["effort"], "none");
        let input = body.to_string().len() as f64 + 512.;
        let output = body["max_tokens"].as_u64().unwrap() as f64;
        // Reserve even for a crash or a timed-out response. Use the same
        // price ceilings as Sable's actual router, never an average cost.
        let ceiling = &body["provider"]["max_price"];
        let reserve = (input * ceiling["prompt"].as_f64().unwrap()
            + output * ceiling["completion"].as_f64().unwrap())
            / 1e6;
        assert!(
            meter.spent + reserve <= CAP,
            "Spend cap reached before sending"
        );
        meter.record(reserve, "reserve");
        let start = Instant::now();
        let reply = if edit {
            WinHttpTransport.writing(body, limit.as_secs())
        } else {
            http::raw_cleanup(body, limit)
        };
        let ms = start.elapsed().as_millis();
        let response = reply.as_ref().ok().cloned().unwrap_or_default();
        let usage = &response["usage"];
        let tokens_in = usage["prompt_tokens"].as_f64().unwrap_or(input);
        let tokens_out = usage["completion_tokens"].as_f64().unwrap_or(output);
        let cost = usage["cost"]
            .as_f64()
            .unwrap_or((tokens_in * 0.012 + tokens_out * 0.12) / 1e6);
        assert!(cost.is_finite() && cost >= 0.);
        meter.record(
            cost - reserve,
            &format!(
                "call={cost:.12} in={tokens_in} out={tokens_out} estimated={}",
                !usage["cost"].is_number()
            ),
        );
        run.calls.push(json!({"response":response,"concern":concern,"ms":ms,"cost":cost,"estimated":!usage["cost"].is_number(),
            "input":tokens_in,"output":tokens_out,"error":reply.as_ref().err().map(|e| match e {
                VoiceError::NoKey=>"No key", VoiceError::Unauthorized=>"Unauthorized", VoiceError::NoCredits=>"No credits",
                VoiceError::NoHost{..}=>"No host", VoiceError::Api(..)=>"API", _=>"Transport"
            })}));
        reply
    }
}

impl Transport for Recorder {
    fn transcribe(&self, _: &SttRequest<'_>) -> Result<String, VoiceError> {
        unreachable!()
    }
    fn ask(&self, _: &AskRequest<'_>) -> Result<AskReply, VoiceError> {
        unreachable!()
    }
    fn cleanup(&self, r: &CleanupRequest<'_>) -> Result<String, VoiceError> {
        let body = http::contextual(r.payload(MODEL), r.screen, r.style == CleanupStyle::Clean);
        http::cleanup_text(&self.send(body, r.patience(), false)?)
    }
    fn chat(
        &self,
        body: Value,
        seconds: u64,
        _: &mut dyn FnMut(http::Piece<'_>) -> bool,
    ) -> Result<Value, VoiceError> {
        self.send(body, Duration::from_secs(seconds), true)
    }
}

fn config(take: &Value) -> PipelineConfig {
    let mut c = PipelineConfig::default();
    c.preferences.voice_cleanup_model = MODEL.to_owned();
    c.preferences.voice_mode = VoiceMode::Cloud;
    c.preferences.voice_polish = true;
    c.preferences.cleanup_strength = take.get("strength").map_or(CleanupStrength::Thorough, |s| {
        serde_json::from_value(s.clone()).unwrap()
    });
    c.preferences.spoken_lists = take["spoken_lists"].as_bool().unwrap_or(true);
    let style = take["style"].as_str().unwrap_or("Default");
    c.cleanup_style = *CleanupStyle::ALL
        .iter()
        .find(|s| {
            s.label().eq_ignore_ascii_case(style) || format!("{s:?}").eq_ignore_ascii_case(style)
        })
        .expect("Unknown style");
    if let Some(s) = take["instructions"].as_str() {
        c.preferences
            .style_instructions
            .insert(c.cleanup_style.label().into(), s.to_owned());
    }
    let app = take["target"]
        .as_str()
        .or(take["app"].as_str())
        .unwrap_or("");
    assert!(!app.contains(['/', '\\']), "Use synthetic display names");
    c.screen.app = app.into();
    // These synthetic desktop chat cases describe the composer. Unknown
    // fields and embedded terminals can be exercised separately.
    c.screen.field_lines = match take["field"].as_str() {
        Some("terminal") => platform_win::insert::FieldLines::Single,
        Some("multiline") => platform_win::insert::FieldLines::Multiple,
        None if app.eq_ignore_ascii_case("T3 Code") => platform_win::insert::FieldLines::Multiple,
        _ => platform_win::insert::FieldLines::Unknown,
    };
    c.screen.style = match app.to_ascii_lowercase().trim_end_matches(".exe") {
        "t3code" | "t3 code" | "vs code" | "code" | "powershell" | "windows terminal"
        | "windowsterminal" => AppStyle::Technical,
        "slack" | "discord" | "teams" => AppStyle::Chat,
        "outlook" => AppStyle::Email,
        _ => AppStyle::Neutral,
    };
    c.screen.single_line = take["single_line"].as_bool().unwrap_or(false);
    c.screen.terms = serde_json::from_value(
        take.get("terms")
            .or(take.get("screen"))
            .cloned()
            .unwrap_or(json!([])),
    )
    .unwrap();
    if !app.is_empty() || !c.screen.terms.is_empty() {
        c.screen.state = ScreenContextState::Active;
    }
    c.screen.selection = take["selection"].as_str().unwrap_or_default().into();
    c
}

#[allow(unexpected_cfgs, dead_code, unused_imports)]
mod previous {
    #[cfg(dictation_083)]
    include!("dictation/previous.rs");
    #[cfg(not(dictation_083))]
    pub fn write(_: &str, _: &super::PipelineConfig, _: &super::Recorder) -> super::Writing {
        panic!("Prepare the 0.8.3 comparison build first");
    }
}
#[allow(unused_imports)]
use voice::context;

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [mode, input, output, ledger, versions, repeats] = &args[..] else {
        panic!(
            "--live-synthetic|--review-synthetic|--replay input.json output.json ledger|- new|both|old repetitions"
        );
    };
    let replay = mode == "--replay";
    let review = mode == "--review-synthetic";
    assert!(replay || review || mode == "--live-synthetic");
    let takes: Vec<Value> = serde_json::from_slice(&fs::read(input).unwrap()).unwrap();
    let repeat: usize = repeats.parse().unwrap();
    assert!((1..=10).contains(&repeat) && matches!(&versions[..], "new" | "old" | "both"));
    let mut file = File::create_new(output).unwrap();
    let recorder = Recorder(Mutex::new(Run {
        meter: (!replay).then(|| Meter::open(ledger)),
        calls: vec![],
        replay: vec![],
    }));
    let mut rows = vec![];
    for row in &takes {
        let take = if replay || review { &row["take"] } else { row };
        let c = config(take);
        let text = take
            .get("wish")
            .or(take.get("said"))
            .and_then(Value::as_str)
            .unwrap();
        assert!(!text.is_empty() && !take["id"].is_null());
        assert_eq!(
            take["wish"].is_string(),
            !c.screen.selection.trim().is_empty()
        );
        for pass in 0..repeat {
            for old in [pass % 2 == 0, pass % 2 != 0] {
                let version = if old { "old" } else { "new" };
                if versions != "both" && versions != version || replay && row["version"] != version
                {
                    continue;
                }
                if review {
                    assert!(row["calls"][0]["response"].is_object());
                    recorder.0.lock().unwrap().replay = vec![row["calls"][0].clone()];
                } else if replay {
                    recorder.0.lock().unwrap().replay = row["calls"].as_array().unwrap().clone();
                }
                let start = Instant::now();
                let written = if old {
                    previous::write(text, &c, &recorder)
                } else if c.screen.selection.is_empty() {
                    pipeline::clean_dictation(text, &c, &recorder)
                } else {
                    pipeline::edit_selection(text, &c, &recorder, &AtomicBool::new(false))
                };
                let mut run = recorder.0.lock().unwrap();
                let calls = std::mem::take(&mut run.calls);
                let ms = start.elapsed().as_millis();
                let spent = run.meter.as_ref().map_or(0., |m| m.spent);
                println!(
                    "{} {version} {} {ms}ms total={spent:.8}",
                    take["id"], written.status
                );
                let failed = calls.iter().any(|call| !call["error"].is_null());
                rows.push(json!({"take":take,"version":version,"pass":if replay {row["pass"].clone()} else {pass.into()},
                    "status":written.status,"reason":written.reason,"final":written.text,"ms":ms,"calls":calls}));
                // Only a paid run needs a checkpoint after every request.
                if !replay {
                    use std::io::Seek;
                    file.rewind().unwrap();
                    serde_json::to_writer_pretty(&mut file, &rows).unwrap();
                    file.flush().unwrap();
                }
                assert!(
                    !failed || replay,
                    "Transport failed. Results saved up to the failed call"
                );
            }
        }
    }
    if replay {
        serde_json::to_writer_pretty(&mut file, &rows).unwrap();
        file.flush().unwrap();
    }
}
