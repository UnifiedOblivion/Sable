//! Deterministic local transcript cleanup and OpenRouter style prompts
//! matching Vellum's dictation styles (`Raw`, `Clean`, `Concise`, `Email`, `Code`).

use crate::context::{AppStyle, ScreenContext};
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
/// Runs without network access and preserves clean input.
pub fn apply_local(raw: &str, style: CleanupStyle) -> String {
    match style {
        CleanupStyle::Raw => raw.trim().to_owned(),
        CleanupStyle::Clean => tidy_words(raw, false, false),
        CleanupStyle::Concise => tidy_words(raw, true, false),
        CleanupStyle::Email => format_email_layout(&tidy_words(raw, false, false)),
        CleanupStyle::Code => format_code_spoken_tokens(&tidy_words(raw, false, true)),
    }
}

fn normalized(word: &str) -> String {
    word.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

// A single substitution or adjacent transposition in a long identifier is safe
// enough to consider. Never approximate short common words or numbers.
fn close(a: &str, b: &str) -> bool {
    if a.len() < 8
        || !a.is_ascii()
        || !b.is_ascii()
        || a.len() != b.len()
        || a.as_bytes()[..3] != b.as_bytes()[..3]
    {
        return false;
    }
    let mut diffs = a
        .bytes()
        .zip(b.bytes())
        .enumerate()
        .filter(|(_, (x, y))| x != y);
    let Some((i, (x, y))) = diffs.next() else {
        return true;
    };
    x.is_ascii_alphabetic()
        && y.is_ascii_alphabetic()
        && diffs
            .next()
            .is_none_or(|(j, pair)| j == i + 1 && pair == (y, x) && diffs.next().is_none())
}

pub fn correct_terms(raw: &str, terms: &[String]) -> String {
    if terms.is_empty() {
        return raw.into();
    }
    let keys: Vec<_> = terms.iter().map(|t| normalized(t)).collect();
    let mut result = String::new();
    for line in raw.split('\n') {
        let words: Vec<_> = line.split_whitespace().collect();
        let mut i = 0;
        while i < words.len() {
            let mut key = String::new();
            let mut found = None;
            for (j, &word) in words.iter().enumerate().skip(i).take(4) {
                key.push_str(&normalized(word));
                if let Some(idx) = keys
                    .iter()
                    .position(|k| *k == key)
                    .or_else(|| keys.iter().position(|k| close(k, &key)))
                {
                    let last = word.trim_end_matches([',', '.', '?', '!', ':', ';']);
                    found = Some((idx, j, &word[last.len()..]));
                }
                if word.ends_with([',', '.', '?', '!', ':', ';']) {
                    break;
                }
            }
            if i > 0 {
                result.push(' ')
            }
            if let Some((idx, j, suffix)) = found {
                result.push_str(&terms[idx]);
                result.push_str(suffix);
                i = j + 1;
            } else {
                result.push_str(words[i]);
                i += 1
            }
        }
        result.push('\n');
    }
    result.pop();
    result
}

fn punctuation(raw: &str) -> String {
    let mut out = String::new();
    let mut words = raw.split_whitespace().peekable();
    while let Some(w) = words.next() {
        let next = words
            .peek()
            .copied()
            .map(strip_edge_punct)
            .unwrap_or_default();
        let symbol = match strip_edge_punct(w).to_ascii_lowercase().as_str() {
            "comma" => ",",
            "period" => ".",
            "question" if next.eq_ignore_ascii_case("mark") => {
                words.next();
                "?"
            }
            "new" if next.eq_ignore_ascii_case("line") => {
                words.next();
                "\n"
            }
            "like"
                if w.ends_with(',')
                    || out.is_empty()
                    || out.ends_with(',')
                    || out.ends_with(" um")
                    || out.ends_with(" uh") =>
            {
                continue
            }
            _ => "",
        };
        if symbol.is_empty() {
            if !out.is_empty() && !out.ends_with('\n') {
                out.push(' ')
            }
            out.push_str(w)
        } else {
            out.push_str(symbol)
        }
    }
    out
}

/// One local pass for partial hypotheses, offline finals and AI fallback.
pub fn format(raw: &str, style: CleanupStyle, screen: &ScreenContext) -> String {
    if style == CleanupStyle::Raw {
        return apply_local(raw, style);
    }
    let continued = !screen.before_caret.trim().is_empty()
        && !screen.before_caret.ends_with('\n')
        && !screen.before_caret.trim_end().ends_with(['.', '?', '!']);
    let style = if style == CleanupStyle::Clean && screen.style == AppStyle::Email {
        CleanupStyle::Email
    } else {
        style
    };
    let spoken = punctuation(&raw.replace('\n', " new line "));
    let mut lines = Vec::new();
    for (i, line) in spoken.lines().enumerate() {
        let line = if style == CleanupStyle::Clean
            && (screen.style == AppStyle::Technical || i == 0 && continued)
        {
            let raw = tidy_words(line, false, true);
            raw.split_inclusive(' ')
                .scan(i != 0 || !continued, |cap, tok| {
                    let technical = tok.contains(['_', '/', '\\', ':'])
                        || tok.trim_end().trim_end_matches('.').contains('.')
                        || tok.chars().skip(1).any(char::is_uppercase);
                    let word = if *cap && !technical {
                        capitalize_sentences(tok)
                    } else {
                        tok.into()
                    };
                    *cap = tok.trim_end().ends_with(['.', '?', '!']);
                    Some(word)
                })
                .collect()
        } else if style == CleanupStyle::Clean && screen.style == AppStyle::Chat {
            let chat = tidy_words(line, false, false);
            capitalize_sentences(chat.trim_start_matches("You know, "))
        } else {
            apply_local(line, style)
        };
        lines.push(line);
    }
    correct_terms(&lines.join("\n"), &screen.terms)
}

#[cfg(test)]
mod tests {
    #[test]
    fn context_preserves_spelling_and_sentence_boundaries() {
        let screen = ScreenContext {
            terms: vec!["OpenRouter".into(), "useEffect".into(), "sable.exe".into()],
            ..Default::default()
        };
        assert_eq!(format("um open router comma the the use effect period new line start sable exe question mark",CleanupStyle::Clean,&screen),"OpenRouter, the useEffect.\nStart sable.exe?");
        assert_eq!(correct_terms("open ruoter", &screen.terms), "OpenRouter");
        assert_eq!(
            format("I like coffee", CleanupStyle::Clean, &screen),
            "I like coffee"
        );
    }
    use super::*;

    #[test]
    fn app_adaptation_and_raw_bypass() {
        let mut screen = ScreenContext {
            style: AppStyle::Technical,
            ..Default::default()
        };
        assert_eq!(
            format("useEffect opens src/lib.rs", CleanupStyle::Clean, &screen),
            "useEffect opens src/lib.rs"
        );
        screen.style = AppStyle::Email;
        assert_eq!(
            format("hi Pat comma please check", CleanupStyle::Clean, &screen),
            "Hi Pat,\n\nPlease check."
        );
        screen.style = AppStyle::Chat;
        assert_eq!(
            format("you know, please check", CleanupStyle::Clean, &screen),
            "Please check"
        );
        screen.before_caret = "Please ".into();
        assert_eq!(
            format("check period then call", CleanupStyle::Clean, &screen),
            "check. Then call"
        );
        assert_eq!(
            format("um check period", CleanupStyle::Raw, &screen),
            "um check period"
        );
    }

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
