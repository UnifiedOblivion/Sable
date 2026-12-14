//! Deterministic local transcript cleanup and OpenRouter style prompts
//! matching Vellum's dictation styles (`Raw`, `Clean`, `Concise`, `Email`, `Code`).

use platform_win::preferences::CleanupStyle;

/// Human-readable label shown in the Active Notch live dictation chip and Settings.
pub fn style_label(style: CleanupStyle) -> &'static str {
    match style {
        CleanupStyle::Raw => "Raw",
        CleanupStyle::Clean => "Clean",
        CleanupStyle::Concise => "Concise",
        CleanupStyle::Email => "Email",
        CleanupStyle::Code => "Code",
    }
}

/// Whether a style benefits from an optional LLM cleanup pass (with deterministic
/// local fallback when offline or STT-only).
pub fn needs_llm_cleanup(style: CleanupStyle) -> bool {
    matches!(
        style,
        CleanupStyle::Concise | CleanupStyle::Email | CleanupStyle::Code
    )
}

/// Structured system prompt guidance sent to OpenRouter for cleanup styles.
pub fn cleanup_prompt(style: CleanupStyle) -> &'static str {
    match style {
        CleanupStyle::Raw => {
            "Return the dictated transcript verbatim without modifying wording, casing, or punctuation."
        }
        CleanupStyle::Clean => {
            "Clean up spoken dictation without changing the speaker's meaning or voice. Remove filler sounds (um, uh, er, hmm), repeated stutter words, and stray spacing; keep natural punctuation and casing. Output only the cleaned text."
        }
        CleanupStyle::Concise => {
            "Tighten spoken dictation into crisp, direct prose. Remove fillers, hedging, and repetition while preserving every fact, number, and intent. Output only the tightened text."
        }
        CleanupStyle::Email => {
            "Format spoken dictation as a clear, polite email body. Remove fillers and stutters, fix punctuation, and put greeting and sign-off on clean lines when present. Output only the email text without a subject header unless dictated."
        }
        CleanupStyle::Code => {
            "Clean up technical developer dictation. Remove spoken fillers while preserving code identifiers, camelCase, snake_case, paths, CLI flags, and symbols verbatim. Convert obvious spoken syntax words when clearly intended. Output only the cleaned text."
        }
    }
}

const FILLERS: &[&str] = &[
    "um", "umm", "uh", "uhh", "uhm", "er", "erm", "ah", "ahh", "hmm", "hm",
];

const CONCISE_HEDGES: &[&str] = &["basically", "literally", "actually"];

fn strip_edge_punct(tok: &str) -> &str {
    tok.trim_matches(|c: char| matches!(c, ',' | '.' | ';' | ':' | '!' | '?'))
}

fn is_filler(tok: &str) -> bool {
    let core = strip_edge_punct(tok).to_ascii_lowercase();
    !core.is_empty() && FILLERS.contains(&core.as_str())
}

fn is_hedge(tok: &str) -> bool {
    let core = strip_edge_punct(tok).to_ascii_lowercase();
    !core.is_empty() && CONCISE_HEDGES.contains(&core.as_str())
}

fn collapse_whitespace(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_space = false;
    for ch in raw.trim().chars() {
        if ch == '\r' {
            continue;
        }
        if ch == '\n' {
            while out.ends_with(' ') {
                out.pop();
            }
            if !out.ends_with('\n') {
                out.push('\n');
            }
            prev_space = false;
        } else if ch.is_whitespace() {
            if !prev_space && !out.is_empty() && !out.ends_with('\n') {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out.trim().to_owned()
}

fn fix_punctuation_spacing(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        if matches!(ch, ',' | '.' | '?' | '!' | ';' | ':') && out.ends_with(' ') {
            out.pop();
        }
        if matches!(ch, ',' | ';' | ':' | '.' | '?' | '!')
            && out.ends_with(ch)
            && !(ch == '.' && i + 1 < chars.len() && chars[i + 1] == '.')
        {
            continue;
        }
        out.push(ch);
    }
    out
}

fn capitalize_sentences(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut cap_next = true;
    for ch in s.chars() {
        if cap_next && ch.is_alphabetic() {
            for up in ch.to_uppercase() {
                out.push(up);
            }
            cap_next = false;
        } else {
            out.push(ch);
            if matches!(ch, '.' | '!' | '?' | '\n') {
                cap_next = true;
            } else if !ch.is_whitespace() && !matches!(ch, '"' | '\'' | '(' | '[') {
                cap_next = false;
            }
        }
    }
    out
}

fn tidy_words(input: &str, drop_hedges: bool, preserve_case: bool) -> String {
    let collapsed = collapse_whitespace(input);
    let mut kept: Vec<String> = Vec::new();
    let mut last_core = String::new();

    for raw_tok in collapsed.split(' ') {
        if raw_tok.is_empty() {
            continue;
        }
        if is_filler(raw_tok) {
            continue;
        }
        if drop_hedges && is_hedge(raw_tok) {
            continue;
        }
        let mut tok = raw_tok.to_owned();
        // Standalone lowercase "i" -> "I" (except in Code style).
        if !preserve_case {
            if tok == "i" {
                tok = "I".into();
            } else if let Some(rest) = tok.strip_prefix("i'") {
                tok = format!("I'{rest}");
            }
        }
        // Collapse immediate consecutive duplicate words ("we we" -> "we").
        let core = strip_edge_punct(&tok).to_ascii_lowercase();
        if !core.is_empty()
            && core == last_core
            && core.chars().all(|c| c.is_ascii_alphabetic())
            && kept
                .last()
                .is_some_and(|prev| !prev.ends_with(['.', '!', '?', ',', ';', ':']))
        {
            continue;
        }
        last_core = core;
        kept.push(tok);
    }

    let joined = fix_punctuation_spacing(&kept.join(" "));
    let cleaned = if drop_hedges {
        remove_phrase_hedges(&joined)
    } else {
        joined
    };
    let cleaned = fix_punctuation_spacing(&collapse_whitespace(&cleaned));
    if preserve_case {
        cleaned
    } else {
        capitalize_sentences(&cleaned)
    }
}

fn remove_phrase_hedges(s: &str) -> String {
    let mut out = s.to_owned();
    for phrase in [
        "you know, ",
        "You know, ",
        "you know ",
        "You know ",
        "I mean, ",
        "i mean, ",
        "kind of ",
        "sort of ",
    ] {
        out = out.replace(phrase, "");
    }
    out
}

fn format_code_spoken_tokens(s: &str) -> String {
    let mut out = s.to_owned();
    for (spoken, sym) in [
        (" double colon ", "::"),
        (" arrow ", " -> "),
        (" open paren ", "("),
        (" close paren", ")"),
        (" semicolon", ";"),
    ] {
        out = out.replace(spoken, sym);
    }
    collapse_whitespace(&out)
}

fn format_email_layout(s: &str) -> String {
    let mut out = s.trim().to_owned();
    if out.is_empty() {
        return out;
    }
    if !out.ends_with(['.', '!', '?']) {
        out.push('.');
    }
    // Put leading greeting ("Hi Alex," / "Hello team,") on its own paragraph line.
    for opener in ["Hi ", "Hello ", "Dear "] {
        if out.starts_with(opener) {
            if let Some(comma) = out.find(',') {
                if comma > opener.len() && comma < 32 {
                    let head = out[..=comma].trim();
                    let rest = out[comma + 1..].trim();
                    if !rest.is_empty() {
                        out = format!("{head}\n\n{}", capitalize_sentences(rest));
                    }
                }
            }
            break;
        }
    }
    // Put trailing sign-off on a clean paragraph line.
    for signoff in [" Thanks,", " Best,", " Regards,", " Cheers,"] {
        if let Some(idx) = out.rfind(signoff) {
            let body = out[..idx].trim();
            let tail = out[idx..].trim();
            if !body.is_empty() {
                out = format!("{body}\n\n{tail}");
                break;
            }
        }
    }
    out
}

/// Apply deterministic local cleanup for `style`.
/// Runs zero allocations/network calls when offline and preserves clean input.
pub fn apply_local(raw: &str, style: CleanupStyle) -> String {
    match style {
        CleanupStyle::Raw => raw.trim().to_owned(),
        CleanupStyle::Clean => tidy_words(raw, false, false),
        CleanupStyle::Concise => tidy_words(raw, true, false),
        CleanupStyle::Email => format_email_layout(&tidy_words(raw, false, false)),
        CleanupStyle::Code => format_code_spoken_tokens(&tidy_words(raw, false, true)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_preserves_verbatim_trimmed_text() {
        assert_eq!(
            apply_local("  um, the the quick test  ", CleanupStyle::Raw),
            "um, the the quick test"
        );
    }

    #[test]
    fn clean_removes_fillers_stutters_and_fixes_spacing() {
        assert_eq!(
            apply_local(
                "um, we we should ship , uh, i think tomorrow .",
                CleanupStyle::Clean
            ),
            "We should ship, I think tomorrow."
        );
        // Clean prose passes through unchanged.
        let exact = "Schedule the Sable architecture review for Thursday at three PM.";
        assert_eq!(apply_local(exact, CleanupStyle::Clean), exact);
    }

    #[test]
    fn concise_trims_hedges_and_fillers() {
        assert_eq!(
            apply_local(
                "um basically you know we should actually deploy kind of now.",
                CleanupStyle::Concise
            ),
            "We should deploy now."
        );
    }

    #[test]
    fn email_structures_greeting_and_signoff() {
        assert_eq!(
            apply_local(
                "hi Alex, um please review the release notes. Thanks, Oblivion",
                CleanupStyle::Email
            ),
            "Hi Alex,\n\nPlease review the release notes.\n\nThanks, Oblivion."
        );
    }

    #[test]
    fn code_preserves_identifiers_and_spoken_syntax() {
        assert_eq!(
            apply_local(
                "um call artifacts double colon Store arrow open paren root close paren semicolon",
                CleanupStyle::Code
            ),
            "call artifacts::Store ->(root);"
        );
    }

    #[test]
    fn prompts_and_labels_exist_for_all_five_styles() {
        for style in CleanupStyle::ALL {
            assert!(!style_label(*style).is_empty());
            assert!(cleanup_prompt(*style).len() > 24);
        }
        assert!(!needs_llm_cleanup(CleanupStyle::Raw));
        assert!(!needs_llm_cleanup(CleanupStyle::Clean));
        assert!(needs_llm_cleanup(CleanupStyle::Concise));
        assert!(needs_llm_cleanup(CleanupStyle::Email));
        assert!(needs_llm_cleanup(CleanupStyle::Code));
    }
}
