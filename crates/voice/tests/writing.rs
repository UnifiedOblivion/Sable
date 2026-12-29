use platform_win::preferences::{CleanupStrength, CleanupStyle, Phrase, Preferences};
use serde_json::{json, Value};
use std::sync::{atomic::AtomicBool, Mutex};
use voice::{
    cleanup,
    context::{AppStyle, ScreenContext},
    http::{AskReply, AskRequest, CleanupRequest, SttRequest, Transport, VoiceError},
    pipeline::{clean_dictation, edit_selection, PipelineConfig},
};

struct Answers(&'static str, Mutex<Vec<String>>);
impl Transport for Answers {
    fn transcribe(&self, _: &SttRequest<'_>) -> Result<String, VoiceError> {
        unreachable!()
    }
    fn ask(&self, _: &AskRequest<'_>) -> Result<AskReply, VoiceError> {
        unreachable!()
    }
    fn cleanup(&self, _: &CleanupRequest<'_>) -> Result<String, VoiceError> {
        Ok(self.0.into())
    }
    fn complete(&self, body: Value, _: &mut dyn FnMut(&str)) -> Result<Value, VoiceError> {
        let mut requests = self.1.lock().unwrap();
        requests.push(body.to_string());
        let answer = if requests.len() == 1 {
            "Send 15 boxes to Mo."
        } else {
            self.0
        };
        Ok(json!({"choices":[{"message":{"content":answer}}]}))
    }
}

#[test]
fn repair_is_shared_but_raw_and_intentional_words_survive() {
    let screen = ScreenContext::default();
    let said = "Um, we we need to check the list on Monday, no wait, Friday and whatnot. Keep PNG or whatever format works.";
    for &style in CleanupStyle::ALL {
        for &cleanup_strength in CleanupStrength::ALL {
            let p = Preferences {
                cleanup_strength,
                ..Default::default()
            };
            let got = cleanup::dictation(said, style, &screen, &p);
            if style == CleanupStyle::Raw {
                assert_eq!(got, said);
                continue;
            }
            assert!(
                got.to_lowercase()
                    .contains("we need to check the list on friday."),
                "{style:?} {got}"
            );
            assert!(
                got.contains("PNG or whatever format works"),
                "{style:?} {got}"
            );
            assert!(!got.contains("Um,") && !got.contains("whatnot"));
        }
    }
    let p = Preferences::default();
    let code = |s| cleanup::dictation(s, CleanupStyle::Code, &screen, &p);
    assert_eq!(
        code("Review the outline. Check the time. Review the outline."),
        "Review the outline. Check the time."
    );
    assert_eq!(
        code("Um, we should, we should use main::parse --strict ../lib/a.rs or whatever."),
        "we should use main::parse --strict ../lib/a.rs."
    );
    assert_eq!(
        code("Do you know what happens next?"),
        "Do you know what happens next?"
    );
    assert_eq!(code("Er kommt um sieben Uhr."), "Er kommt um sieben Uhr.");
    let concise = |s| cleanup::dictation(s, CleanupStyle::ConciseCode, &screen, &p);
    assert_eq!(
        concise("I would like you to check retryCount. Keep the fallback."),
        "Check retryCount. Keep the fallback."
    );
    assert_eq!(
        concise("I want you to know that I might be late."),
        "I want you to know that I might be late."
    );
}

#[test]
fn terms_and_layout_follow_meaning_and_destination() {
    let mut screen = ScreenContext {
        app: "T3 Code".into(),
        style: AppStyle::Technical,
        ..Default::default()
    };
    let mut p = Preferences::default();
    let style = CleanupStyle::ConciseCode;
    for s in ["X high", "x-high", "extra high", "Xhigh"] {
        let raw = format!("{s} effort for the reviewer.");
        assert_eq!(
            cleanup::dictation(&raw, style, &screen, &p),
            "xhigh effort for the reviewer."
        );
    }
    let raw = "The shelf is X high. They have extra high ceilings.";
    assert_eq!(cleanup::dictation(raw, style, &screen, &p), raw);
    let height = "The agent says the shelf is X high and the room has extra high ceilings.";
    assert_eq!(cleanup::dictation(height, style, &screen, &p), height);
    let raw = "X high effort.";
    screen.terms = vec!["XHigh".into()];
    assert_eq!(cleanup::dictation(raw, style, &screen, &p), "XHigh effort.");
    p.dictionary.push(Phrase {
        spoken: "x high".into(),
        written: "Ultra".into(),
    });
    assert_eq!(cleanup::dictation(raw, style, &screen, &p), "Ultra effort.");
    let raw = "Check the cache, fix the sidebar, and test the reader.";
    for app in [
        "T3 Code",
        "Claude",
        "ChatGPT",
        "Codex",
        "Windows Terminal",
        "pwsh",
    ] {
        screen.app = app.into();
        for &style in CleanupStyle::ALL {
            let result = cleanup::dictation(raw, style, &screen, &p);
            assert_eq!(
                result.matches("• ").count(),
                if screen.permits_lines() && style != CleanupStyle::Raw {
                    3
                } else {
                    0
                },
                "{app} {style:?} {result}"
            );
        }
    }
    screen.app = "Claude".into();
    p.spoken_lists = false;
    assert!(!cleanup::dictation(raw, style, &screen, &p).contains('\n'));
    p.spoken_lists = true;
    screen.single_line = true;
    assert!(!cleanup::dictation(raw, style, &screen, &p).contains('\n'));
    screen.single_line = false;
    for short in ["Red, white and blue.", "Milk and eggs."] {
        assert_eq!(cleanup::dictation(short, style, &screen, &p), short);
    }
}

#[test]
fn one_dubious_sentence_does_not_discard_the_rest() {
    let raw = "On Monday check the release notes. Send 12 copies to Mo before Friday.";
    let reply = "On Monday, check the release notes. Send 18 copies to Mo before Friday.";
    for &style in CleanupStyle::ALL
        .iter()
        .filter(|s| **s != CleanupStyle::Raw)
    {
        let mut c = PipelineConfig {
            cleanup_style: style,
            ..Default::default()
        };
        c.preferences.voice_polish = true;
        let written = clean_dictation(raw, &c, &Answers(reply, Default::default()));
        assert_eq!(
            written.status, "partial",
            "{style:?} {} {}",
            written.reason, written.text
        );
        assert!(
            written.text.contains("On Monday, check the release notes.")
                && written.text.contains("12 copies")
        );
    }
}

#[test]
fn a_model_cannot_reply_or_swap_technical_details() {
    let c = PipelineConfig {
        cleanup_style: CleanupStyle::Code,
        ..Default::default()
    };
    for (said, answer) in [
        ("Can we ship on Friday?", "Yes, we can ship on Friday."),
        ("Will it rain tomorrow", "It will rain tomorrow."),
        (
            "Use parseRow in src/table.rs with --strict.",
            "Use parserow in src/table.rs with --strict.",
        ),
        ("Send it to Nora unless Alex agrees.", "Send it to Nora."),
        (
            "Do not update the list. Update the table.",
            "Update the list. Do not update the table.",
        ),
        ("I think the key might expire.", "The key will expire."),
    ] {
        let written = clean_dictation(said, &c, &Answers(answer, Default::default()));
        assert_ne!(written.status, "used", "{said} => {answer}");
        assert_eq!(written.text, said);
    }
}

#[test]
fn edit_repairs_one_failure_and_keeps_all_wishes() {
    let mut c = PipelineConfig::default();
    c.screen.selection = "Please send 12 boxes to Mo before Friday.".into();
    for wish in [
        "Make it clearer and more professional but keep the deadline.",
        "Make this more concise.",
        "Fix this.",
        "Make it more coherent.",
    ] {
        let answers = Answers("Send 12 boxes to Mo before Friday.", Default::default());
        let result = edit_selection(wish, &c, &answers, &AtomicBool::new(false));
        assert_eq!(result.status, "used", "{wish} {}", result.reason);
        let calls = answers.1.lock().unwrap();
        assert_eq!(calls.len(), 2);
        assert!(
            calls[1].contains("every number") && (wish == "Fix this." || calls[1].contains(wish))
        );
    }
    let twice = Answers("Send 15 boxes to Mo.", Default::default());
    let out = edit_selection("Make this concise.", &c, &twice, &AtomicBool::new(false));
    assert_eq!(out.status, "refused");
    assert_eq!(out.text, c.screen.selection);
    assert_eq!(twice.1.lock().unwrap().len(), 2);
    c.screen.single_line = true;
    let multiline = Answers("Send 12 boxes to Mo\nbefore Friday.", Default::default());
    let out = edit_selection(
        "Make this concise.",
        &c,
        &multiline,
        &AtomicBool::new(false),
    );
    assert_eq!(out.status, "refused");
    assert_eq!(out.text, c.screen.selection);
    assert_eq!(out.reason, "Single-line destination");
}
