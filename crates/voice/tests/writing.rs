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
        "• Review the outline.\n• Check the time.\n• Review the outline."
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
fn spoken_restarts_leave_real_clause_boundaries_alone() {
    let c = ScreenContext::default();
    let p = Preferences::default();
    let code = |s: &str| cleanup::dictation(s, CleanupStyle::Code, &c, &p);
    for (said, want) in [
        ("Right now it, it feels warm.", "Right now it feels warm."),
        (
            "The fan shouldn't, it shouldn't stop.",
            "The fan shouldn't stop.",
        ),
        (
            "For tonight we need to, we need to book seats.",
            "For tonight we need to book seats.",
        ),
        ("It didn't, didn't arrive.", "It didn't arrive."),
        (
            "After that it does nothing, it does nothing and exits.",
            "After that it does nothing and exits.",
        ),
        ("Blue and and orange.", "Blue and orange."),
        (
            "They get lost, they get lost and nobody checks.",
            "They get lost and nobody checks.",
        ),
        (
            "Give me ten percent off, off this ticket.",
            "Give me ten percent off this ticket.",
        ),
        (
            "Also können wir, ähm, können wir am Montag, nein, am Freitag kommen?",
            "Also können wir am Freitag kommen?",
        ),
        (
            "Auf Mittwoch verschieben, nein, auf Freitag?",
            "Auf Freitag verschieben?",
        ),
    ] {
        assert_eq!(code(said), want, "{said}");
    }
    for said in [
        "If you like it, it stays.",
        "We shouldn't, it shouldn't stop either.",
        "I can't tell you what we need to, we need to be careful.",
        "It didn't, didn't it?",
        "You asked what it does, it does nothing.",
        "Say 'and' and 'or'.",
        "If they get lost, they get lost and that's it.",
        "It's off, off we go.",
        "Kommen wir um sieben Uhr?",
        "Nein, am Donnerstag nicht.",
    ] {
        assert_eq!(code(said), said);
    }
}

#[test]
fn coding_commands_notes_and_questions_have_safe_local_forms() {
    let mut c = ScreenContext {
        app: "Windows Terminal".into(),
        style: AppStyle::Technical,
        ..Default::default()
    };
    let mut p = Preferences::default();
    let code = |s: &str| cleanup::dictation(s, CleanupStyle::Code, &c, &p);
    assert_eq!(
        code("git commit dash m restore window title"),
        "git commit -m \"restore window title\""
    );
    assert_eq!(code("git commit dash m $title"), "git commit dash m $title");
    assert_eq!(
        code("three things, first read, second write, third test"),
        "Three things, first read, second write, third test"
    );
    assert_eq!(code("git status"), "git status");
    let notes = "First draft ready. Wait for the review.";
    assert!(!cleanup::dictation(notes, CleanupStyle::Notes, &c, &p).contains('\n'));
    c = ScreenContext::default();
    assert_eq!(
        cleanup::dictation(notes, CleanupStyle::Notes, &c, &p),
        "• First draft ready.\n• Wait for the review."
    );
    let ask = "Three questions: Is the room free, how many people fit, and can we set up early?";
    let list = cleanup::dictation(ask, CleanupStyle::Email, &c, &p);
    assert_eq!(list.matches("• ").count(), 3, "{list}");
    assert_eq!(list.matches('?').count(), 3, "{list}");
    let three = cleanup::dictation(
        "What's the price? Which seats are free? Is food included?",
        CleanupStyle::Clean,
        &c,
        &p,
    );
    assert_eq!(three.matches("• ").count(), 3, "{three}");
    p.spoken_lists = false;
    assert!(cleanup::dictation(notes, CleanupStyle::Notes, &c, &p).contains('•'));
    assert!(!cleanup::dictation(ask, CleanupStyle::Email, &c, &p).contains('•'));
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
    for (raw, want) in [
        (
            "Set it to extra high and run the tests.",
            "Set it to xhigh and run the tests.",
        ),
        ("Run Atlas on x high.", "Run Atlas on xhigh."),
        ("We need extra high shelves.", "We need extra high shelves."),
        (
            "The box is X high and Y wide.",
            "The box is X high and Y wide.",
        ),
    ] {
        for s in [style, CleanupStyle::Clean] {
            assert_eq!(cleanup::dictation(raw, s, &screen, &p), want);
        }
    }
    let neutral = ScreenContext::default();
    assert_eq!(
        cleanup::dictation("With Atlas on x high.", CleanupStyle::Clean, &neutral, &p),
        "With Atlas on xhigh."
    );
    assert_eq!(
        cleanup::dictation("Set it to extra high.", CleanupStyle::Clean, &neutral, &p),
        "Set it to extra high."
    );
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
    let raw = "Check the cache. Fix the sidebar. Test the reader.";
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
        if style != CleanupStyle::Clean {
            assert_eq!(written.status, "refused", "{style:?} {}", written.text);
            assert!(written.text.contains("12 copies"));
            continue;
        }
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
fn translated_dictation_keeps_dates_and_amounts() {
    let mut cfg = PipelineConfig {
        cleanup_style: CleanupStyle::Casual,
        ..Default::default()
    };
    cfg.preferences.style_instructions.insert(
        cfg.cleanup_style.label().into(),
        "Always write in English.".into(),
    );
    let said = "Kannst du am Montag fünf Kerzen kaufen? Wir brauchen sie für den Kuchen.";
    let good = "Can you buy five candles on Monday? We need them for the cake.";
    let out = clean_dictation(said, &cfg, &Draft(good, Default::default()));
    assert_eq!(out.status, "used", "{}", out.reason);
    for bad in [
        good.replace("five", "six"),
        good.replace("Monday", "Friday"),
    ] {
        let out = clean_dictation(said, &cfg, &Draft(&bad, Default::default()));
        assert_eq!(out.status, "refused", "{bad}");
    }
}

#[test]
fn times_and_units_keep_the_same_values() {
    let cfg = PipelineConfig {
        cleanup_style: CleanupStyle::Code,
        ..Default::default()
    };
    for (said, answer, wrong) in [
        (
            "Le cours commence à cinq heures et demie dans la grande salle.",
            "Le cours commence à 5 h 30 dans la grande salle.",
            "Le cours commence à 5 h 15 dans la grande salle.",
        ),
        (
            "Der Markt öffnet am dritten Juni um zehn Uhr.",
            "Der Markt öffnet am 3. Juni um 10 Uhr.",
            "Der Markt öffnet am 4. Juni um 10 Uhr.",
        ),
        (
            "Change the delay from fifteen minutes to five minutes.",
            "Change the delay from 15 minutes to 5 minutes.",
            "Change the delay from 15 minutes to 6 minutes.",
        ),
        (
            "It starts at ten past four.",
            "It starts at 4:10.",
            "It starts at 4:15.",
        ),
        (
            "Be there at five minutes to ten.",
            "Be there at 9:55.",
            "Be there at 10:05.",
        ),
        (
            "We will be there at half eight.",
            "We will be there at 8:30.",
            "We will be there at 7:30.",
        ),
        (
            "Wir kommen um viertel nach fünf am Bahnhof an.",
            "Wir kommen um 5:15 Uhr am Bahnhof an.",
            "Wir kommen um 5:45 Uhr am Bahnhof an.",
        ),
        (
            "El tren sale a las cinco y cuarto.",
            "El tren sale a las 5:15.",
            "El tren sale a las 5:45.",
        ),
        (
            "Wait for three and a half hours.",
            "Wait for 3.5 h.",
            "Wait for 3.5 min.",
        ),
        (
            "The sample weighs six milligrams.",
            "The sample weighs 6 mg.",
            "The sample weighs 6 kg.",
        ),
        (
            "The other path is four kilometres long.",
            "The other path is 4 km long.",
            "The other path is 4 m long.",
        ),
    ] {
        let out = clean_dictation(said, &cfg, &Draft(answer, Default::default()));
        assert_eq!(out.status, "used", "{said} -> {answer}: {}", out.reason);
        let out = clean_dictation(said, &cfg, &Draft(wrong, Default::default()));
        assert_eq!(out.status, "refused", "{said} -> {wrong}");
    }
}

#[test]
fn dates_need_correction_and_changed_rank_or_tense_needs_review() {
    let cfg = PipelineConfig {
        cleanup_style: CleanupStyle::Code,
        ..Default::default()
    };
    for (said, answer) in [
        (
            "We meet on the third of July.",
            "We meet on the fifth of July.",
        ),
        (
            "Wir reisen am achten April nach Hamburg.",
            "Wir reisen am neunten April nach Hamburg.",
        ),
    ] {
        assert_eq!(
            clean_dictation(said, &cfg, &Draft(answer, Default::default())).status,
            "refused"
        );
    }
    for (said, answer) in [
        (
            "The blue book is on the fourth shelf.",
            "The blue book is on the third shelf.",
        ),
        (
            "The guide called the office.",
            "The guide will call the office.",
        ),
        (
            "The guests arrived at the house.",
            "The guests are arriving at the house.",
        ),
        (
            "The driver is going to wait here.",
            "The driver waits here.",
        ),
        (
            "Ich werde den Brief morgen schicken.",
            "Ich schicke den Brief morgen.",
        ),
        (
            "El cliente va a llamar al jefe.",
            "El cliente llama al jefe.",
        ),
    ] {
        let out = clean_dictation(said, &cfg, &Draft(answer, Default::default()));
        assert_eq!(out.reason, "Check the facts", "{said} -> {answer}");
    }
}
#[test]
fn terminal_prompts_stay_prose_and_never_gain_commands() {
    let mut cfg = PipelineConfig {
        cleanup_style: CleanupStyle::Code,
        ..Default::default()
    };
    cfg.screen.app = "WindowsTerminal.exe".into();
    for (said, wrong) in [
        ("delete the temp folder", "rm -rf temp"),
        ("list the files", "ls -la"),
        ("project-tool show", "project-tool show -A"),
        ("orion convert source", "orion convert source/*"),
        ("orion copy notes", "orion copy /notes"),
        ("orion show status", "orion clear status"),
        ("Please check the build", "Please check the build | more"),
        ("Please print the logs", "Please print the logs > out.log"),
    ] {
        let out = clean_dictation(said, &cfg, &Draft(wrong, Default::default()));
        assert_eq!(out.status, "refused", "{said} -> {wrong}");
        assert_eq!(out.text, said);
        assert_eq!(out.reason, "Keep the exact command and options");
    }
    for said in [
        "please explain the warnings",
        "review the changes before we merge",
        "what went wrong with the deployment",
        "can you show me the tests",
        "find the first failing example",
        "summarize the last three commits",
        "the output has a typo",
        "refactor this function without changing behavior",
        "write a test for this case",
        "do not change the default",
    ] {
        let end = if said.starts_with("what ") || said.starts_with("can ") {
            "?"
        } else {
            "."
        };
        let good = format!("{}{}{end}", said[0..1].to_ascii_uppercase(), &said[1..]);
        let out = clean_dictation(said, &cfg, &Draft(&good, Default::default()));
        assert_eq!(out.status, "used", "{said}: {}", out.reason);
        assert_eq!(out.text, good);
    }
    let said = "Python is my favourite language dash I love it.";
    cfg.screen.terms = vec!["daily_totals".into(), "data/archive".into()];
    for (request, reply) in [
        (
            "Write the daily totals table first.",
            "Write the daily_totals table first.",
        ),
        (
            "Find the files in data slash archive.",
            "Find the files in data/archive.",
        ),
    ] {
        let out = clean_dictation(request, &cfg, &Draft(reply, Default::default()));
        assert_eq!(out.text, reply, "{}", out.reason);
        assert_eq!(out.status, "used", "{}", out.reason);
    }
    assert!(
        !cleanup::dictation(said, cfg.cleanup_style, &cfg.screen, &cfg.preferences).contains("-I")
    );
}
#[test]
fn writing_and_paste_agree_about_the_focused_field() {
    use platform_win::insert::FieldLines;
    for (app, class, native_single, multiple) in [
        ("Code.exe", "native-edit-context", false, true),
        ("Code.exe", "xterm-helper-textarea", false, false),
        ("T3 Code (Nightly).exe", "ProseMirror", false, true),
        ("T3 Code (Nightly).exe", "t3-ghostty-input", false, false),
        ("T3 Code (Beta)", "ProseMirror", false, true),
        ("T3 Code (Beta)", "t3-ghostty-input", false, false),
        ("T3 Code (Beta)", "", false, false),
        ("Writer", "input", false, false),
        ("Writer", "", true, false),
        ("Writer", "", false, true),
        ("Writer", "ghostty-textarea", false, false),
        ("Ghostty.exe", "textarea", false, false),
        ("Rio", "", false, false),
        ("MobaXterm.exe", "", false, false),
        ("SecureCRT.exe", "", false, false),
    ] {
        let field = FieldLines::classify(class, native_single);
        let screen = ScreenContext {
            app: app.into(),
            field_lines: field,
            ..Default::default()
        };
        assert_eq!(screen.permits_lines(), multiple, "writing in {app} {class}");
        let pasted = field.for_paste(app, false, "one\ntwo");
        assert_eq!(pasted.contains('\n'), multiple, "pasting in {app} {class}");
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
    c.preferences.review_edits = false;
    let out = edit_selection("Make this concise.", &c, &twice, &AtomicBool::new(false));
    assert_eq!(out.status, "refused");
    assert_eq!(out.text, c.screen.selection);
    assert_eq!(twice.1.lock().unwrap().len(), 2);
    c.preferences.review_edits = true;
    for reply in ["OK", "Send 12 boxes to Mo before Saturday."] {
        let repair = Answers(reply, Default::default());
        let out = edit_selection("Make this concise.", &c, &repair, &AtomicBool::new(false));
        assert_eq!(out.status, "review");
        assert!(out.reason.contains("number"));
        assert_eq!(out.text, "Send 15 boxes to Mo.");
        assert_eq!(repair.1.lock().unwrap().len(), 2);
    }
    c.screen.single_line = true;
    c.preferences.review_edits = false;
    let multiline = Answers("Send 12 boxes to Mo\nbefore Friday.", Default::default());
    let out = edit_selection(
        "Make this concise.",
        &c,
        &multiline,
        &AtomicBool::new(false),
    );
    assert_eq!(out.status, "refused");
    assert_eq!(out.text, c.screen.selection);
    // The first, single-line proposal still has the wrong number. A
    // multiline second answer cannot replace it in this destination.
    assert!(out.reason.contains("number"));
}

#[test]
fn one_repair_must_keep_the_other_facts_too() {
    struct Model(&'static str, Mutex<u8>);
    impl Transport for Model {
        fn transcribe(&self, _: &SttRequest<'_>) -> Result<String, VoiceError> {
            unreachable!()
        }
        fn ask(&self, _: &AskRequest<'_>) -> Result<AskReply, VoiceError> {
            unreachable!()
        }
        fn cleanup(&self, _: &CleanupRequest<'_>) -> Result<String, VoiceError> {
            Ok("Send 8 tickets to Nola on Monday.".into())
        }
        fn chat(
            &self,
            body: Value,
            seconds: u64,
            _: &mut dyn FnMut(voice::http::Piece<'_>) -> bool,
        ) -> Result<Value, VoiceError> {
            *self.1.lock().unwrap() += 1;
            assert!(seconds <= 7);
            let input: Value =
                serde_json::from_str(body["messages"][1]["content"].as_str().unwrap()).unwrap();
            assert!(input["concern"].as_str().unwrap().contains("number"));
            assert!(input["source"].as_str().unwrap().contains("6 tickets"));
            assert!(input["rewrite"].as_str().unwrap().contains("8 tickets"));
            Ok(json!({"choices":[{"finish_reason":"stop","message":{"content":self.0}}]}))
        }
    }
    let c = PipelineConfig {
        cleanup_style: CleanupStyle::Code,
        ..Default::default()
    };
    for (answer, status) in [
        ("OK", "refused"),
        ("Send 6 tickets to Nora on Monday.", "refused"),
        ("Send 6 tickets to Nola on Monday.", "used"),
    ] {
        let model = Model(answer, Mutex::new(0));
        let out = clean_dictation("Please send 6 tickets to Nola on Monday.", &c, &model);
        assert_eq!(out.status, status, "{answer} {}", out.reason);
        assert!(out.text.contains("6 tickets to Nola on Monday."));
        assert_eq!(*model.1.lock().unwrap(), 1);
    }
}

#[test]
fn spoken_screen_prefixes_are_consumed_once() {
    for (spoken, term) in [
        ("dash dash purple", "--purple"),
        ("dot profile", ".profile"),
        ("slash inbox", "/inbox"),
        ("underscore box", "_box"),
        ("at river", "@river"),
    ] {
        let c = ScreenContext {
            terms: vec![term.into()],
            ..Default::default()
        };
        let got = cleanup::dictation(
            &format!("Use {spoken} today."),
            CleanupStyle::Code,
            &c,
            &Preferences::default(),
        );
        assert_eq!(got, format!("Use {term} today."));
        assert_eq!(cleanup::correct_terms(&got, &c.terms), got);
    }
}

#[test]
fn a_command_can_spell_a_long_option_but_not_add_one() {
    let c = PipelineConfig {
        cleanup_style: CleanupStyle::Code,
        ..Default::default()
    };
    let local = cleanup::dictation(
        "cargo test dash dash quiet",
        c.cleanup_style,
        &c.screen,
        &c.preferences,
    );
    assert_eq!(local, "cargo test --quiet");
    let prose = "A dash dash option appears here.";
    assert_eq!(
        cleanup::dictation(prose, c.cleanup_style, &c.screen, &c.preferences),
        prose
    );
    for extra in [
        "cargo test -- --quiet",
        "cargo test --quiet --verbose",
        "cargo test --quiet && echo more",
    ] {
        let out = clean_dictation(
            "cargo test dash dash quiet",
            &c,
            &Answers(extra, Default::default()),
        );
        assert_eq!(out.text, local);
    }
}

#[test]
fn effort_and_height_can_share_a_sentence() {
    let c = ScreenContext {
        app: "Codex".into(),
        ..Default::default()
    };
    let raw = "Use extra high reasoning, the ceiling is X high.";
    assert_eq!(
        cleanup::dictation(raw, CleanupStyle::Clean, &c, &Preferences::default()),
        "Use xhigh reasoning, the ceiling is X high."
    );
    let raw = "The ceiling is X high, use extra high effort.";
    assert_eq!(
        cleanup::dictation(raw, CleanupStyle::Code, &c, &Preferences::default()),
        "The ceiling is X high, use xhigh effort."
    );
}

#[test]
fn restarts_after_a_negative_answer_preserve_the_negative() {
    let c = ScreenContext::default();
    let local = |s: &str| cleanup::dictation(s, CleanupStyle::Code, &c, &Preferences::default());
    assert_eq!(
        local("Sorry no we haven't, we haven't unpacked."),
        "Sorry no we haven't unpacked."
    );
    assert_eq!(
        local("I wonder if they haven't, they haven't called."),
        "I wonder if they haven't, they haven't called."
    );
}

struct Draft<'a>(&'a str, Mutex<Vec<Value>>);

#[test]
fn local_repairs_preserve_directions_uncertainty_and_negated_corrections() {
    let c = ScreenContext::default();
    let local = |s: &str| cleanup::dictation(s, CleanupStyle::Code, &c, &Preferences::default());
    for s in [
        "Lift the lid. Give it a stir. Lift the lid.",
        "The kettle takes five minutes or something like that.",
        "The fare was 37 or something like that, before tax.",
        "Print design, clean water and open space all matter.",
        "Die Fähre kommt am Sonntag an. Bitte warte dort.",
        "Wir kommen nicht am Montag, nein, am Freitag.",
        "He is not in on Thursday, no, on Friday.",
        "The name doesn't, it doesn't matter why, fit on the badge.",
    ] {
        assert_eq!(local(s), s);
    }
    assert_eq!(
        local("Pay by cheque, cash or whatever."),
        "Pay by cheque or cash."
    );
}

#[test]
fn commands_keep_their_arguments_and_effort_has_a_domain() {
    let c = ScreenContext::default();
    let local = |s: &str| cleanup::dictation(s, CleanupStyle::Code, &c, &Preferences::default());
    assert_eq!(
        local("git commit dash m don't sort"),
        "git commit -m \"don't sort\""
    );
    assert_eq!(local("rm dash r logs"), "rm -r logs");
    assert_eq!(
        local("git push dash dash force dash with dash lease"),
        "git push --force-with-lease"
    );
    assert_eq!(
        local("Run Opus on extra high and Sonnet on low."),
        "Run Opus on xhigh and Sonnet on low."
    );
    assert_eq!(
        local("That agent has extra high fees."),
        "That agent has extra high fees."
    );
    let plain = "Thank you for your extra high effort.";
    assert_eq!(
        cleanup::dictation(plain, CleanupStyle::Email, &c, &Preferences::default()),
        plain
    );
}
impl Transport for Draft<'_> {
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
        let mut calls = self.1.lock().unwrap();
        let answer = if calls.is_empty()
            && body["messages"][1]["content"]
                .as_str()
                .unwrap()
                .contains("\"selection\"")
        {
            self.0
        } else {
            "faithful PASS"
        };
        calls.push(body);
        Ok(json!({"choices":[{"message":{"content":answer},"finish_reason":"stop"}]}))
    }
}
fn proposed(old: &str, wish: &str, draft: &'static str) -> String {
    let mut c = PipelineConfig::default();
    c.preferences.review_edits = false;
    c.screen.selection = old.into();
    edit_selection(
        wish,
        &c,
        &Draft(draft, Default::default()),
        &AtomicBool::new(false),
    )
    .text
}

#[test]
fn partial_selections_remain_open_unless_punctuation_is_requested() {
    let s = "we sat on the grass until";
    assert_eq!(
        proposed(s, "Fix the capitalization", "We sat on the grass until."),
        "We sat on the grass until"
    );
    assert_eq!(
        proposed("we sat here", "Add a full stop", "We sat here."),
        "We sat here."
    );
}

#[test]
fn negative_adjectives_can_replace_the_same_explicit_negation() {
    for (a, b) in [
        (
            "The key is not valid. Check it again.",
            "The key is invalid. Check it again.",
        ),
        (
            "These boots are not comfortable.",
            "These boots are uncomfortable.",
        ),
        ("The fee is not refundable.", "The fee is non-refundable."),
        ("Die Seite ist nicht sicher.", "Die Seite ist unsicher."),
    ] {
        assert_eq!(proposed(a, "Make it shorter", b), b);
    }
    let s = "The key is not valid. Check it again.";
    assert_eq!(
        proposed(s, "Make it shorter", "The key is valid. Check it again."),
        s
    );
}

#[test]
fn an_indirect_question_can_become_a_direct_one() {
    for (s, answer) in [
        (
            "I was wondering if the hall is available?",
            "Is the hall available?",
        ),
        ("Do you know if the shop is open?", "Is the shop open?"),
        ("Ich frage, ob der Bus kommt?", "Kommt der Bus?"),
    ] {
        assert_eq!(proposed(s, "Simplify the question", answer), answer);
    }
    let old = "Do you know if the cabin is free if we book now?";
    assert_eq!(
        proposed(old, "Simplify the question", "Is the cabin free?"),
        old
    );
}

#[test]
fn changing_confidence_requires_a_wish_and_preserves_conditions() {
    let s = "I think the notice might be short. We need 21 days if the tenant requests it.";
    let b = "The notice is short. We need 21 days if the tenant requests it.";
    assert_eq!(proposed(s, "Make it more confident", b), b);
    assert_eq!(proposed(s, "Make it shorter", b), s);
    assert_eq!(
        proposed(s, "Make it firm", "The notice is short. We need 21 days."),
        s
    );
    assert_eq!(
        proposed(
            s,
            "Make it firm",
            "The notice is short. We need 31 days if the tenant requests it."
        ),
        s
    );
}

#[test]
fn a_correction_does_not_negate_a_later_action() {
    for phrase in [
        "no wait",
        "no actually",
        "no sorry",
        "nein warte",
        "no espera",
    ] {
        let c = PipelineConfig {
            cleanup_style: CleanupStyle::Code,
            ..Default::default()
        };
        let said = format!(
            "Use wool, {phrase}, cotton for the lining. There's no rush. The tailor can wait."
        );
        let draft = "Use cotton for the lining. There's no rush. The tailor can wait.";
        let model = Draft(draft, Default::default());
        assert_eq!(clean_dictation(&said, &c, &model).text, draft, "{said}");
    }
}

#[test]
fn a_positive_verdict_only_clears_a_named_wording_difference() {
    let c = PipelineConfig {
        cleanup_style: CleanupStyle::Code,
        ..Default::default()
    };
    for (source, answer, item, allowed) in [
        (
            "The tiles have a French pattern. Keep the border plain.",
            "The tiles have a pattern. Keep the border plain.",
            "French",
            true,
        ),
        (
            "Bring 45 roses for the dinner. Keep the box.",
            "Bring 54 roses for the dinner. Keep the box.",
            "45",
            false,
        ),
        (
            "Bring roses if the florist agrees. Keep the box.",
            "Bring roses. Keep the box.",
            "if",
            false,
        ),
        (
            "Do not bring roses for dinner. Keep the box.",
            "Bring roses for dinner. Keep the box.",
            "not",
            false,
        ),
        (
            "Read garden.txt before dinner. Keep the box.",
            "Read seeds.txt before dinner. Keep the box.",
            "garden.txt",
            false,
        ),
        (
            "Bring roses to Kim for dinner. Keep the box.",
            "Bring roses to Pia for dinner. Keep the box.",
            "Kim",
            false,
        ),
    ] {
        let draft = Draft(answer, Default::default());
        let written = clean_dictation(source, &c, &draft);
        let calls = draft.1.lock().unwrap();
        assert_eq!(calls.len(), 1, "{source}");
        let data: Value =
            serde_json::from_str(calls[0]["messages"][1]["content"].as_str().unwrap()).unwrap();
        let concern = data["concern"].as_str().unwrap();
        assert!(
            concern.contains(item) && concern.to_lowercase().contains("from"),
            "{concern}"
        );
        assert_eq!(written.status == "used", allowed, "{source}");
    }
}

#[test]
fn the_source_distinguishes_a_physical_height_from_effort() {
    let c = PipelineConfig {
        cleanup_style: CleanupStyle::Code,
        ..Default::default()
    };
    for (said, answer, want) in [
        (
            "The rail is X high. Please measure it.",
            "The rail is xhigh. Please measure it.",
            "The rail is X high. Please measure it.",
        ),
        (
            "The fence is X high. Use x high effort.",
            "The fence is xhigh. Use xhigh effort.",
            "The fence is X high. Use xhigh effort.",
        ),
        (
            "Keep it on extra high and send the results.",
            "Keep it on extra high and send the results.",
            "Keep it on xhigh and send the results.",
        ),
        (
            "Switch to extra high pressure.",
            "Switch to extra high pressure.",
            "Switch to extra high pressure.",
        ),
        (
            "Put the projector on the extra high table.",
            "Put the projector on the extra high table.",
            "Put the projector on the extra high table.",
        ),
    ] {
        let model = Draft(answer, Default::default());
        let out = clean_dictation(said, &c, &model);
        assert_eq!(out.text, want, "{said}");
        assert_eq!(out.status, "used", "{said}");
        assert!(model.1.lock().unwrap().is_empty(), "{said}");
    }
    let mut c = c;
    c.preferences.dictionary.push(Phrase {
        spoken: "extra high".into(),
        written: "Ultra".into(),
    });
    let out = clean_dictation(
        "Set it to extra high.",
        &c,
        &Draft("Set it to xhigh.", Default::default()),
    );
    assert_eq!(out.text, "Set it to Ultra.");
}
#[test]
fn only_an_agent_chat_keeps_added_code_markup() {
    use platform_win::insert::FieldLines;
    let mut c = PipelineConfig {
        cleanup_style: CleanupStyle::Code,
        ..Default::default()
    };
    c.screen.field_lines = FieldLines::Multiple;
    let said = "Check exportCsv in src/table.ts before merging.";
    c.screen.terms = vec!["exportCsv".into(), "src/table.ts".into()];
    let draft = "Check `exportCsv` in `src/table.ts` before **merging**.";
    for (app, want) in [
        ("VS Code", said),
        ("Windows Terminal", said),
        (
            "T3 Code",
            "Check `exportCsv` in `src/table.ts` before merging.",
        ),
    ] {
        c.screen.app = app.into();
        let model = Draft(draft, Default::default());
        let out = clean_dictation(said, &c, &model);
        assert_eq!(
            (out.status, out.text.as_str()),
            ("used", want),
            "{app} {}",
            out.reason
        );
        assert!(model.1.lock().unwrap().is_empty(), "{app}");
    }
    c.screen.single_line = true;
    assert_eq!(
        clean_dictation(said, &c, &Draft(draft, Default::default())).text,
        said
    );
    c.screen.single_line = false;
    c.cleanup_style = CleanupStyle::Concise;
    assert_eq!(
        clean_dictation(said, &c, &Draft(draft, Default::default())).text,
        said
    );
    let wrong = "Check `exportCsv` in `src/tables.ts` before merging.";
    assert_ne!(
        clean_dictation(said, &c, &Draft(wrong, Default::default())).status,
        "used"
    );
}
#[test]
fn a_model_cannot_join_a_spoken_word_to_a_number() {
    let c = PipelineConfig {
        cleanup_style: CleanupStyle::Concise,
        ..Default::default()
    };
    for (said, draft, want) in [
        (
            "Wir fahren um halb elf nach Hause.",
            "Wir fahren um halb11 nach Hause.",
            "Wir fahren um halb 11 nach Hause.",
        ),
        (
            "I think the garden is ready.",
            "I think thegarden is ready.",
            "I think the garden is ready.",
        ),
        (
            "We can wait for version 12.",
            "We can wait for version12.",
            "We can wait for version 12.",
        ),
    ] {
        let out = clean_dictation(said, &c, &Draft(draft, Default::default()));
        assert_eq!(out.text, want, "{said}");
    }
}
#[test]
fn spoken_command_comparison_uses_the_whole_original() {
    let config = PipelineConfig {
        cleanup_style: CleanupStyle::Code,
        ..Default::default()
    };
    let cases: Vec<Value> = serde_json::from_str(include_str!("cleanup_commands.json")).unwrap();
    for case in cases {
        let said = case["said"].as_str().unwrap();
        let good = case["expected"].as_str().unwrap();
        let wrong = case["wrong"].as_str().unwrap_or("");
        let model = Draft(good, Default::default());
        let out = clean_dictation(said, &config, &model);
        assert_eq!(
            (out.status, out.text.as_str()),
            ("used", good),
            "{said}: {}",
            out.reason
        );
        assert!(
            model.1.lock().unwrap().is_empty(),
            "{said} triggered a second call"
        );
        if !wrong.is_empty() {
            let model = Draft(wrong, Default::default());
            let out = clean_dictation(said, &config, &model);
            assert_eq!(out.status, "refused", "{said} -> {wrong}");
            assert_eq!(model.1.lock().unwrap().len(), 1);
        }
    }
}
#[test]
fn spoken_separators_keep_command_boundaries() {
    let config = PipelineConfig {
        cleanup_style: CleanupStyle::Code,
        ..Default::default()
    };
    for (said, answer, expected) in [
        (
            "cargo fmt dash dash dash dash check",
            "cargo fmt ----check",
            "cargo fmt -- --check",
        ),
        (
            "npm run test double dash double dash silent",
            "npm run test ----silent",
            "npm run test -- --silent",
        ),
        (
            "get dash content report dot txt",
            "Get -content report.txt",
            "Get-Content report.txt",
        ),
        (
            "write dash output hello pipe measure dash object",
            "Write -Output hello | Measure-Object",
            "Write-Output hello | Measure-Object",
        ),
        (
            "git log dash dash oneline dash n 12",
            "git log --oneline-n 12",
            "git log --oneline -n 12",
        ),
        (
            "git log --stat-n 3",
            "git log --stat-n 3",
            "git log --stat-n 3",
        ),
        (
            "git log dash dash grep equals build dash n 3",
            "git log --grep=build-n 3",
            "git log --grep=build-n 3",
        ),
        (
            "sort dash nr scores dot txt",
            "sort -nr scores.txt",
            "sort -nr scores.txt",
        ),
        (
            "sort dash ru names dot txt",
            "sort -ru names.txt",
            "sort -ru names.txt",
        ),
        (
            "read dash rp hello name",
            "read -rp hello name",
            "read -rp hello name",
        ),
        (
            "cargo run ----custom",
            "cargo run ----custom",
            "cargo run ----custom",
        ),
        (
            "git commit dash m test dash n 12",
            "git commit -m \"test -n 12\"",
            "git commit -m \"test -n 12\"",
        ),
    ] {
        let out = clean_dictation(said, &config, &Draft(answer, Default::default()));
        assert_eq!(out.text, expected, "{said}: {}", out.reason);
    }
}

#[test]
fn changing_who_acts_triggers_a_check_even_after_removing_fillers() {
    let cfg = PipelineConfig::default();
    for (said, answer) in [
        (
            "My cousin asked me to come early. I agreed to help.",
            "I asked my cousin to come early. I agreed to help.",
        ),
        (
            "The hosts brought their own tools. We paid for the food.",
            "We brought our own tools. The hosts paid for the food.",
        ),
        (
            "Well, I think Bea should drive and Luis should read the map.",
            "I think Luis should drive and Bea should read the map.",
        ),
        (
            "Meine Tante hat meinem Bruder das Rad geliehen. Jetzt streiten sie.",
            "Mein Bruder hat meiner Tante das Rad geliehen. Jetzt streiten sie.",
        ),
    ] {
        let model = Draft(answer, Default::default());
        let out = clean_dictation(said, &cfg, &model);
        assert!(!out.reason.is_empty(), "{said} -> {answer}");
        assert_eq!(model.1.lock().unwrap().len(), 1);
    }
}

#[test]
fn commands_are_converted_in_full_or_left_spoken() {
    let local = |said| {
        cleanup::dictation(
            said,
            CleanupStyle::Code,
            &Default::default(),
            &Preferences::default(),
        )
    };
    assert_eq!(
        local("um git commit dash m add the the header"),
        "git commit -m \"add the header\""
    );
    for said in [
        "npm install typescript",
        "git log dash dash oneline dash n 20",
        "cargo test dash dash locked dash dash dash dash test dash threads equals 1",
        "docker run dash dash rm dash it dash p 80 colon 80 nginx",
        "curl -o out.json https://example.test",
    ] {
        assert_eq!(local(said), said);
    }
}
#[test]
fn a_rejected_wording_restores_only_unambiguous_sentences() {
    struct Reply(&'static str, &'static str);
    impl Transport for Reply {
        fn transcribe(&self, _: &SttRequest<'_>) -> Result<String, VoiceError> {
            unreachable!()
        }
        fn ask(&self, _: &AskRequest<'_>) -> Result<AskReply, VoiceError> {
            unreachable!()
        }
        fn cleanup(&self, _: &CleanupRequest<'_>) -> Result<String, VoiceError> {
            Ok(self.0.into())
        }
        fn complete(&self, _: Value, _: &mut dyn FnMut(&str)) -> Result<Value, VoiceError> {
            Ok(json!({"choices":[{"message":{"content":self.1},"finish_reason":"stop"}]}))
        }
    }
    let config = PipelineConfig {
        cleanup_style: CleanupStyle::Code,
        ..Default::default()
    };
    let old = "On Monday bring the plans. The tiles have a French pattern. Keep the border plain.";
    let draft = "On Monday, bring the plans. The tiles have a pattern.\n\nKeep the border plain.";
    let out = clean_dictation(old, &config, &Reply(draft, "The detail is missing. REJECT"));
    assert_eq!(out.reason, "Check the facts");
    assert_eq!(out.status, "partial");
    assert_eq!(
        out.text,
        "On Monday, bring the plans. The tiles have a French pattern.\n\nKeep the border plain."
    );
    for bad in ["OK", "REJECT PASS", "REJECT\nwrong", "no verdict"] {
        assert_eq!(
            clean_dictation(old, &config, &Reply(draft, bad)).status,
            "refused"
        );
    }
    for (source, answer) in [
        (
            "On Monday bring the plans. The tiles have a French pattern.",
            "On Monday, bring the plans. The tiles have a pattern.",
        ),
        (
            "On Monday bring the plans. The tiles have a French pattern. The tiles have a pattern.",
            "On Monday, bring the plans. The tiles have a pattern. The tiles have a pattern.",
        ),
        (
            old,
            "On Tuesday, bring the plans. The tiles have a pattern. Keep the border plain.",
        ),
    ] {
        assert_eq!(
            clean_dictation(source, &config, &Reply(answer, "REJECT")).status,
            "refused",
            "{source}"
        );
    }
}
