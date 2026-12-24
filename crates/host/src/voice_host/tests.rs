//! What Ask shows whole before it goes out, on a shell that shows nothing. The
//! service is a script of its own process, and answers with what it was sent.
use super::*;
use platform_win::preferences::{
    ConnectorConfig, ConnectorToolSummary, ConnectorTransport, ConnectorWriteSafety, Consent,
};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use voice::http::{AskReply, AskRequest, SttRequest, Transport, VoiceError};

struct Com;
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { windows::Win32::System::Com::CoUninitialize() }
    }
}
fn shell() -> (Com, App) {
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() }
    let mut app = App::new(false).unwrap();
    app.island_state(State::Rest);
    app.screens[app.notch_at].notch_surface_mut().shown = true;
    (Com, app)
}

/// Sends one text to the service, and then says that it has.
struct Model(AtomicUsize, String);
impl Transport for Model {
    fn transcribe(&self, _: &SttRequest<'_>) -> std::result::Result<String, VoiceError> {
        unreachable!("it was typed")
    }
    fn ask(&self, _: &AskRequest<'_>) -> std::result::Result<AskReply, VoiceError> {
        unreachable!("the service was asked")
    }
    fn complete(
        &self,
        _: Value,
        _: &mut dyn FnMut(&str),
    ) -> std::result::Result<Value, VoiceError> {
        if self.0.fetch_add(1, Ordering::SeqCst) > 0 {
            return Ok(json!({"choices":[{"message":{"content":"I have sent it."}}]}));
        }
        let arguments = json!({"channel":"#general","text":self.1}).to_string();
        Ok(
            json!({"choices":[{"message":{"tool_calls":[{"id":"a","function":{
            "name":"c0_1_voice-host-test_post_message","arguments":arguments}}]}}]}),
        )
    }
}
fn until(app: &mut App, ready: impl Fn(&App) -> bool) {
    let end = Instant::now() + Duration::from_secs(20);
    while !ready(app) {
        assert!(Instant::now() < end, "it never came");
        std::thread::sleep(Duration::from_millis(5));
        app.voice_tick(now())
    }
}
fn post(app: &mut App, text: &str) {
    let windows = std::env::var("SystemRoot").unwrap();
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let script = here.with_file_name("voice").join(r"tests\mcp-fixture.ps1");
    let tool = |name: &str, read_only| ConnectorToolSummary {
        name: name.into(),
        description: String::new(),
        read_only,
    };
    let service = ConnectorConfig {
        id: "voice-host-test".into(),
        name: "Workbench".into(),
        enabled: true,
        transport: ConnectorTransport::LocalStdio,
        command: format!(r"{windows}\System32\WindowsPowerShell\v1.0\powershell.exe"),
        args: vec![
            "-NoProfile".into(),
            "-NonInteractive".into(),
            "-File".into(),
            script.to_string_lossy().into_owned(),
        ],
        cached_tools: vec![tool("get_info", true), tool("post_message", false)],
        ..Default::default()
    };
    app.bar.prefs.voice_mode = VoiceMode::Cloud;
    app.bar.prefs.ask_model_acts = Consent::Allowed;
    // An edit is only copied here. What Ask was told to send is sent.
    app.bar.prefs.voice_insert_mode = InsertBehavior::CopyOnly;
    let config = PipelineConfig {
        acts: true,
        typed: Some("post in the workbench what we agreed on".into()),
        audible_tts: false,
        speak_replies: false,
        preferences: app.bar.prefs.clone(),
        connectors: vec![service],
        write_safety: ConnectorWriteSafety::ConfirmInNotch,
        ..Default::default()
    };
    app.island_mut().asking = true;
    app.island_state(State::Active);
    app.voice_engine.submit_capture(
        voice::pipeline::synthetic_capture(440., 10),
        Mode::Ask { web_search: false },
        config,
        None,
        Arc::new(Model(AtomicUsize::new(0), text.into())),
    )
}

#[test]
fn a_long_text_of_ask_is_shown_whole_and_waits_for_a_yes() {
    let (_com, mut app) = shell();
    let text = format!(
        "{}and the door code is 4471",
        "we meet at nine, ".repeat(20)
    );
    for yes in [true, false] {
        post(&mut app, &text);
        until(&mut app, |a| a.edit_review.is_some());
        let island = app.island();
        assert!(island.reviewing && !island.editing && !island.copy_only);
        // The number is none of the person's words, and stands at the end.
        assert!(island.numbers_changed);
        let shown = island.live_preview.as_ref().unwrap().text.clone();
        assert!(
            shown.contains("Workbench") && shown.contains(&text),
            "{shown}"
        );
        // Nothing goes on by itself.
        for _ in 0..20 {
            app.voice_tick(now());
            std::thread::sleep(Duration::from_millis(5))
        }
        assert!(app.edit_review.is_some());
        let choice = if yes {
            EditChoice::Apply
        } else {
            EditChoice::Cancel
        };
        app.decide_edit(choice);
        assert!(!app.island().reviewing && app.island().live_preview.is_none());
        until(&mut app, |a| !a.voice_engine.is_active());
        let says = app.deed_steps().words().to_owned();
        let sent = app.island().live_preview.as_ref().map(|p| p.text.clone());
        let told = format!("{says} {}", sent.unwrap_or_default());
        assert_eq!(told.contains("Sent to Workbench"), yes, "{told}");
        assert_eq!(told.contains("Nothing was sent"), !yes, "{told}");
        assert!(!told.contains("I have sent it"), "{told}");
        app.clear_active_voice_notch();
    }
}

#[test]
fn a_review_of_ask_ends_with_the_run() {
    let (_com, mut app) = shell();
    post(&mut app, &"we meet at nine, ".repeat(20));
    until(&mut app, |a| a.edit_review.is_some());
    app.voice_engine.stop_run();
    until(&mut app, |a| !a.voice_engine.is_active());
    // It would hold Esc, and say yes to nothing.
    assert!(app.edit_review.is_none() && !app.island().reviewing);
}
