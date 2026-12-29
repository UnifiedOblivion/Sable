//! Opt-in billable checks of the same provider transports used in Sable.
//! Never records the desktop, clipboard, microphone, or credentials.
use platform_win::preferences::{Preferences, SpeechProvider};
use std::sync::atomic::AtomicBool;
use voice::{
    http::{self, Transport, VoiceError, WinHttpTransport},
    mic, secrets, tts,
};
fn http_error(e: VoiceError) -> String {
    match e {
        VoiceError::Api(code, _) => format!("HTTP {code}"),
        VoiceError::Network(_) => "Network".into(),
        _ => e.to_string(),
    }
}
// Tiny, deterministic work samples. The image is a rendered table of two
// fictional build IDs. No file paths, clipboard or desktop inputs are accepted.
fn compare() -> Result<(), String> {
    use std::time::Instant;
    use voice::context::{Crop, ScreenContext};
    if !secrets::has_key() {
        return Err("Missing OpenRouter key".into());
    }
    let sample = ScreenContext::from_crop(Crop::png(
        include_str!("sample-build.txt").trim().to_owned(),
    ));
    for model in [
        "deepseek/deepseek-v4.1-flash-1214",
        "google/gemini-4-hydrogen",
        "google/gemini-4-neon",
        "openai/gpt-6.2-sol",
    ] {
        for (label,task,source) in [
            ("edit","Make this concise.","I wanted to just let you know that we might ship ElevenLabs on May 12, but only if Jo approves the $45 limit. Please do not announce it yet."),
            ("code","Polish the sentence. Keep the identifier, path, and flag exactly as written.","Basically, I just wanted to mention that you should never run syncAccounts with --force in src/jobs.ts unless staging is offline."),
        ]{
            let mut body=http::build_edit_payload(model,task,source);
            body["max_tokens"]=1000.into();
            let start=Instant::now();
            let reply=WinHttpTransport.complete(body,&mut |_|{}).map_err(http_error).and_then(|r|http::edit_response(&r,source).ok_or("No complete edit".into()));
            println!("{model} {label} {}ms {reply:?}",start.elapsed().as_millis());
        }
        let blank = ScreenContext::default();
        for (label, screen, prompt) in [
            (
                "ask",
                &blank,
                "Only reply with the number remaining if 3 groups of 7 tickets are sold out of 60.",
            ),
            (
                "vision",
                &sample,
                "Which build is paused? Reply with only its code and the color of that row.",
            ),
        ] {
            let start = Instant::now();
            let reply = WinHttpTransport
                .ask(&http::AskRequest {
                    memory: None,
                    previous: None,
                    model,
                    screen,
                    prompt,
                    web_search: false,
                    private: true,
                })
                .map(|v| v.text)
                .map_err(http_error);
            println!(
                "{model} {label} {}ms {reply:?}",
                start.elapsed().as_millis()
            );
        }
    }
    let pcm = tts::synthesize_pcm(
        "Please send the Eleven Labs report to Joe before Friday. The limit is forty five dollars.",
    )?;
    let mut samples = vec![];
    mic::StreamingResampler::new(pcm.sample_rate, 16000).push_i16(
        &pcm.samples,
        &mut samples,
        160000,
    );
    let wav = mic::encode_wav(&samples, 16000);
    for model in [
        "cohere/transcribe-2",
        "microsoft/mai-transcribe-2.5",
        "elevenlabs/scribe-v2",
    ] {
        let start = Instant::now();
        let reply = WinHttpTransport
            .transcribe(&http::SttRequest {
                model,
                wav: &wav,
                names: &[],
                private: false,
            })
            .map_err(http_error);
        println!("{model} speech {}ms {reply:?}", start.elapsed().as_millis());
    }
    Ok(())
}

fn run(test: &str) -> Result<(), String> {
    let mut prefs = Preferences::default();
    match test {
        "compare" => return compare(),
        "compare-output" => {
            use platform_win::preferences::CleanupStyle;
            use std::time::Instant;
            if !secrets::has_key() {
                return Err("Missing OpenRouter key".into());
            }
            for model in [
                "deepseek/deepseek-v4.1-flash-1214",
                "google/gemini-4-hydrogen",
                "google/gemini-4-neon",
                "openai/gpt-6.2-sol",
            ] {
                let started = Instant::now();
                let reply=WinHttpTransport.cleanup(&http::CleanupRequest{
                    model,screen:&Default::default(),style:CleanupStyle::Email,strength:Default::default(),spoken_lists:true,instructions:"",private:true,
                    raw:"hi jo um please don't change the 45 dollar cap unless Ari agrees in writing by May 12 thanks Sam"
                }).map_err(http_error);
                println!(
                    "{model} email {}ms {reply:?}",
                    started.elapsed().as_millis()
                );
            }
            prefs.speech_provider = SpeechProvider::OpenRouter;
            for (model, name) in [
                ("qwen/qwen-audio-3.1-tts-plus", "longanlingxin_v3.1"),
                ("elevenlabs/eleven-v4-turbo", "sarah"),
                ("speechify/simba-3.5", "beth"),
            ] {
                prefs.router_speech_model = model.into();
                prefs.router_voice = name.into();
                let started = Instant::now();
                let pcm = tts::synthesize_configured(
                    "The report is ready for review.",
                    &prefs,
                    &AtomicBool::new(false),
                );
                let metrics = pcm
                    .map(|pcm| {
                        (
                            pcm.sample_rate,
                            pcm.samples.len(),
                            pcm.samples.iter().any(|v| v.abs() > 0.01),
                        )
                    })
                    .map_err(|_| "No PCM");
                println!(
                    "{model} {name} {}ms {metrics:?}",
                    started.elapsed().as_millis()
                );
            }
        }
        "edit" => {
            if !secrets::has_key() {
                return Err("No OpenRouter key".into());
            }
            let original="I just wanted to remind you that we might ship ElevenLabs on May 12, but only if Jo approves the $45 limit. Please do not announce it yet.";
            let mut body = http::build_edit_payload(
                &prefs.voice_ask_model,
                "Polish this and make it more concise without changing my meaning.",
                original,
            );
            body["max_tokens"] = 1800.into();
            let response = WinHttpTransport
                .complete(body, &mut |_| {})
                .map_err(http_error)?;
            let text = http::edit_response(&response, original).ok_or("No complete edit")?;
            println!("Synthetic edit: {text}");
            if text.len() >= original.len()
                || !["ElevenLabs", "May 12", "Jo", "$45"]
                    .iter()
                    .all(|part| text.contains(part))
                || !["might", "could", "may ", "possible", "potential"]
                    .iter()
                    .any(|part| text.to_lowercase().contains(part))
                || !["not", "n't", "n’t", "hold off", "no announcement"]
                    .iter()
                    .any(|part| text.to_lowercase().contains(part))
            {
                return Err("Review meaning or length".into());
            }
        }
        "ask" | "web" => {
            if !secrets::has_key() {
                return Err("No OpenRouter key".into());
            }
            let web = test == "web";
            let reply=WinHttpTransport.ask(&http::AskRequest{
                memory:None,
                previous:None,
                screen:&Default::default(),model:&prefs.voice_ask_model,
                prompt:if web{"Search the web for the official Rust language site. Reply with its domain only."}else{"What is the sum of 7 and 8? Use digits only."},web_search:web,
                private:true,
            }).map_err(http_error)?;
            println!(
                "Answer characters {}, sources {}",
                reply.text.len(),
                reply.sources.len()
            );
            if !reply
                .text
                .contains(if web { "rust-lang.org" } else { "15" })
            {
                return Err("Unexpected answer".into());
            }
        }
        "eleven" | "speech" => {
            prefs.speech_provider = if test == "eleven" {
                SpeechProvider::ElevenLabs
            } else {
                SpeechProvider::OpenRouter
            };
            let pcm =
                tts::synthesize_configured("The sky is blue.", &prefs, &AtomicBool::new(false))?;
            if pcm.samples.len() < pcm.sample_rate as usize / 5
                || !pcm.samples.iter().any(|v| v.abs() > 0.01)
            {
                return Err("No audible signal".into());
            }
            println!("{} Hz · {} samples", pcm.sample_rate, pcm.samples.len());
        }
        "deepgram" | "stt" => {
            if test == "deepgram" && !secrets::has_deepgram_key() {
                return Err("No Deepgram key".into());
            }
            let audio = tts::synthesize_pcm("The sky is blue today.")?;
            let mut pcm = vec![];
            mic::StreamingResampler::new(audio.sample_rate, 16000).push_i16(
                &audio.samples,
                &mut pcm,
                64000,
            );
            if test == "deepgram" {
                return http::check_deepgram_stream(pcm);
            }
            let words = WinHttpTransport
                .transcribe(&http::SttRequest {
                    model: &prefs.voice_stt_model,
                    wav: &mic::encode_wav(&pcm, 16000),
                    names: &[],
                    private: false,
                })
                .map_err(http_error)?;
            if !words.to_lowercase().contains("blue") {
                return Err("Unexpected transcription".into());
            }
        }
        "route" => {
            use http::{Routed, WebNeed};
            if !secrets::has_key() {
                return Err("No OpenRouter key".into());
            }
            for (prompt, expected) in [
                ("What is nine times seven? Use digits only.", None),
                (
                    "What is the latest stable Rust release?",
                    Some(WebNeed::Search),
                ),
                (
                    "Research whether a heat pump or a gas furnace costs less to run in Minnesota.",
                    Some(WebNeed::Research),
                ),
            ] {
                let started = std::time::Instant::now();
                let routed = WinHttpTransport
                    .route(&http::AskRequest {
                        memory: None,
                        previous: None,
                        screen: &Default::default(),
                        model: &prefs.voice_ask_model,
                        prompt,
                        web_search: false,
                        private: true,
                    })
                    .map_err(http_error)?;
                let need = match &routed {
                    Routed::Web(need) => Some(*need),
                    Routed::Answer(_) => None,
                };
                println!("{need:?} in {} ms", started.elapsed().as_millis());
                if need != expected {
                    return Err(format!("Expected {expected:?}"));
                }
            }
        }
        "research" | "compare-research" => {
            use voice::research::{self, Depth, Job, Step};
            if !secrets::has_key() {
                return Err("No OpenRouter key".into());
            }
            let compare = test == "compare-research";
            let models = if compare {
                vec![
                    "deepseek/deepseek-v4.1-flash-1214",
                    "google/gemini-4-hydrogen",
                    "openai/gpt-6.2-sol",
                    "anthropic/claude-sonnet-5.5",
                ]
            } else {
                vec![prefs.voice_research_model.as_str()]
            };
            // Reports land in the build folder for reading, never in the tree.
            let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../target/research-samples");
            let _ = std::fs::create_dir_all(&out);
            for model in models {
                let job = Job {
                    question: "Is a heat pump or a gas furnace cheaper to run in a cold climate like Minnesota?".into(),
                    context: None,
                    depth: if compare { Depth::Standard } else { Depth::Quick },
                    model: model.into(),
                    private: true,
                };
                let (mut found, mut writing) = (0, false);
                let report =
                    research::run(&WinHttpTransport, &job, &AtomicBool::new(false), &mut |step| {
                        match step {
                            Step::Found(n) => found = n,
                            Step::Writing => writing = true,
                        }
                    });
                let report = match report {
                    Ok(report) => report,
                    Err(e) if compare => {
                        println!("{model}: {e:?}");
                        continue;
                    }
                    Err(e) => return Err(format!("{e:?}")),
                };
                println!(
                    "{model}: {} s, {} searches, {found} pages found, {} cited, ${:.3}, {} words, summary {} characters",
                    report.seconds,
                    report.searches,
                    report.sources.len(),
                    report.cost,
                    report.body.split_whitespace().count(),
                    report.summary.len()
                );
                let name = model.replace('/', "_");
                let _ = std::fs::write(
                    out.join(format!("{name}.md")),
                    format!("> Spoken: {}\n\n{}\n", report.summary, report.body),
                );
                if !compare
                    && (!writing
                        || report.sources.len() < 2
                        || report.summary.is_empty()
                        || !report.body.contains("## Key findings")
                        || !report.body.contains("## Sources"))
                {
                    return Err("Report is missing its findings or sources".into());
                }
            }
        }
        _ => {
            return Err(
                "Expected ask, web, route, research, edit, stt, speech, eleven, deepgram, compare, compare-output or compare-research"
                    .into(),
            )
        }
    }
    Ok(())
}
fn main() {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("--confirm-charges") {
        eprintln!("Pass --confirm-charges and specific tests to send synthetic samples. Provider charges apply.");
        std::process::exit(2);
    }
    let mut failed = false;
    for case in args {
        match run(&case) {
            Ok(()) => println!("{case}: pass"),
            Err(message) => {
                failed = true;
                println!("{case}: {message}")
            }
        }
    }
    if failed {
        std::process::exit(1);
    }
}
