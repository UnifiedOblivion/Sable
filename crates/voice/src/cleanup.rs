//! Dictation styles, local formatting and word corrections shared by live and final text.

use crate::context::{AppStyle, ScreenContext};
use platform_win::preferences::{CleanupStyle, Preferences};

/// Human-readable label shown in the Active Notch live dictation chip and Settings.
pub fn style_label(style: CleanupStyle) -> &'static str {
    style.label()
}

/// Whether a style benefits from an optional LLM cleanup pass (with deterministic
/// local fallback when offline or STT-only).
pub fn needs_llm_cleanup(style: CleanupStyle) -> bool {
    matches!(
        style,
        CleanupStyle::Concise
            | CleanupStyle::Email
            | CleanupStyle::Code
            | CleanupStyle::Notes
            | CleanupStyle::Casual
            | CleanupStyle::Formal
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
            "Tighten spoken dictation into crisp, direct prose. Cut redundancy. Preserve every fact, number, negation, condition and degree of certainty. Output only the tightened text."
        }
        CleanupStyle::Email => {
            "Format spoken dictation as a clear, polite email body. Remove fillers and stutters, fix punctuation, and put greeting and sign-off on clean lines when present. Output only the email text without a subject header unless dictated."
        }
        CleanupStyle::Notes => "Turn the dictation into short bullet notes, one idea per line. Preserve names, facts, decisions and dates. No heading or commentary.",
        CleanupStyle::Casual => "Write a natural chat message in the speaker's own voice. Keep contractions, uncertainty, names, details and questions. No added emoji, greetings or sign-offs. Omit a final period on a short message. Return only the message.",
        CleanupStyle::Formal => "Rewrite as professional correspondence in complete sentences. Preserve every fact and the speaker's intent. Return only the rewritten text.",
        CleanupStyle::Code => {
            "Clean up technical developer dictation. Remove spoken fillers while preserving code identifiers, camelCase, snake_case, paths, CLI flags, and symbols verbatim. Convert obvious spoken syntax words when clearly intended. Output only the cleaned text."
        }
    }
}

const FILLERS: &[&str] = &[
    "um", "umm", "uh", "uhh", "uhm", "er", "erm", "ah", "ahh", "hmm", "hm",
];

const CONCISE_HEDGES: &[&str] = &["basically", "actually"];

fn strip_edge_punct(tok: &str) -> &str {
    tok.trim_matches(|c: char| matches!(c, ',' | '.' | ';' | ':' | '!' | '?'))
}

fn is_filler(tok: &str) -> bool {
    let core = strip_edge_punct(tok).to_ascii_lowercase();
    !core.is_empty()
        && !(core.len() <= 3
            && strip_edge_punct(tok)
                .chars()
                .all(|c| c.is_ascii_uppercase()))
        && (FILLERS.contains(&core.as_str())
            || (core.len() > 2
                && core.len() <= 10
                && core.starts_with('u')
                && (core[1..].chars().all(|c| c == 'h') || core[1..].chars().all(|c| c == 'm'))))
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
        if cap_next && ch.is_alphabetic() && (out.is_empty() || !out.ends_with('.')) {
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
        if drop_hedges
            && is_hedge(raw_tok)
            && (kept.is_empty()
                || raw_tok.ends_with(',')
                || matches!(last_core.as_str(), "should" | "could" | "would"))
        {
            continue;
        }
        let mut tok = raw_tok.to_owned();
        // Only repair marked fragments that restart the same word.
        while kept.last().is_some_and(|word| {
            word.strip_suffix('-').is_some_and(|frag| {
                !frag.is_empty()
                    && frag.len() <= 3
                    && frag.chars().all(|c| c.is_ascii_alphabetic())
                    && tok
                        .to_ascii_lowercase()
                        .starts_with(&frag.to_ascii_lowercase())
            })
        }) {
            kept.pop();
            last_core.clear();
        }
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
            && matches!(
                core.as_str(),
                "i" | "we"
                    | "you"
                    | "he"
                    | "she"
                    | "they"
                    | "it"
                    | "the"
                    | "a"
                    | "an"
                    | "my"
                    | "our"
                    | "and"
                    | "but"
                    | "please"
                    | "can"
                    | "could"
                    | "would"
                    | "should"
                    | "to"
            )
            && !tok.ends_with(['.', ',', '!', '?', ';', ':'])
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

    if drop_hedges
        && kept.len() >= 4
        && kept[kept.len() - 3..kept.len() - 1] == ["kind", "of"]
        && strip_edge_punct(kept.last().unwrap()).eq_ignore_ascii_case("now")
    {
        kept.drain(kept.len() - 3..kept.len() - 1);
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
    for phrase in [
        "you know, ",
        "You know, ",
        "I mean, ",
        "i mean, ",
        "you know we ",
        "You know we ",
    ] {
        if let Some(after) = s.strip_prefix(phrase) {
            return if phrase.ends_with("we ") {
                format!("we {after}")
            } else {
                after.into()
            };
        }
    }
    s.to_owned()
}

pub fn preserves_intent(input: &str, output: &str) -> bool {
    let words = |s: &str| {
        s.split_whitespace()
            .map(|t| strip_edge_punct(t).to_ascii_lowercase())
            .collect::<Vec<_>>()
    };
    let (src, dst) = (words(input), words(output));
    if src.len() >= 12 && dst.len() * 2 < src.len() {
        return false;
    }
    let qualifiers = |v: &[String]| {
        v.iter()
            .filter(|s| {
                matches!(
                    s.as_str(),
                    "no" | "not"
                        | "never"
                        | "unless"
                        | "except"
                        | "without"
                        | "only"
                        | "before"
                        | "after"
                        | "might"
                        | "may"
                        | "must"
                        | "possibly"
                        | "maybe"
                        | "probably"
                        | "if"
                        | "until"
                ) || s.ends_with("n't")
                    || s.ends_with("n’t")
            })
            .cloned()
            .collect::<Vec<_>>()
    };
    qualifiers(&src) == qualifiers(&dst)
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
        CleanupStyle::Casual => {
            let mut message = tidy_words(raw, false, false);
            if message.ends_with('.')
                && message.matches('.').count() == 1
                && !message.contains(['!', '?', '\n'])
                && message.split_whitespace().count() <= 16
                && !["Dr.", "Ms.", "Mr.", "etc."]
                    .iter()
                    .any(|a| message.ends_with(a))
            {
                message.pop();
            }
            message
        }
        CleanupStyle::Concise => tidy_words(raw, true, false),
        CleanupStyle::Email => format_email_layout(&tidy_words(raw, false, false)),
        CleanupStyle::Formal => tidy_words(raw, true, false),
        CleanupStyle::Notes => tidy_words(raw, false, false)
            .split_inclusive(['.', '!', '?'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("• {s}"))
            .collect::<Vec<_>>()
            .join("\n"),
        CleanupStyle::Code => format_code_spoken_tokens(
            &collapse_whitespace(raw)
                .split_whitespace()
                .filter(|w| !is_filler(w))
                .collect::<Vec<_>>()
                .join(" "),
        ),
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

// Numeric spellings only match a visible compound name, never a standalone quantity.
fn numeric_alias(term: &str) -> Option<String> {
    const NUMBERS: [&str; 13] = [
        "Zero", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten",
        "Eleven", "Twelve",
    ];
    NUMBERS.iter().enumerate().find_map(|(i, name)| {
        let rest = term.strip_prefix(name)?;
        (rest.len() >= 2 && rest.starts_with(char::is_uppercase))
            .then(|| format!("{i}{}", normalized(rest)))
    })
}

pub fn correct_terms(raw: &str, terms: &[String]) -> String {
    rewrite(raw, terms, None)
}

struct Term<'a> {
    text: &'a str,
    key: String,
    alias: Option<String>,
}

fn screen_match<'a>(tail: &str, terms: &[Term<'a>]) -> Option<(usize, &'a str)> {
    if terms.is_empty() {
        return None;
    }
    let mut key = String::new();
    let mut found = None;
    let mut end = 0;
    for token in tail.split_inclusive(char::is_whitespace).take(5) {
        let word = token.trim_end();
        let core =
            word.trim_end_matches([',', '.', '?', '!', ':', ';', ')', ']', '”', '"', '’', '\'']);
        let base = core
            .strip_suffix("'s")
            .or_else(|| core.strip_suffix("’s"))
            .unwrap_or(core);
        if base.is_empty() || base.contains(['@', '=', '#']) || base.len() > 96 {
            break;
        }
        key.push_str(&normalized(base));
        let exact = terms
            .iter()
            .find(|t| t.key == key || t.alias.as_ref() == Some(&key));
        let candidate = exact.or_else(|| {
            let mut near = terms
                .iter()
                .filter(|t| close(&t.key, &key) && t.text.chars().skip(1).any(char::is_uppercase));
            let first = near.next()?;
            near.next().is_none().then_some(first)
        });
        if let Some(term) = candidate {
            // Do not rewrite path components, arithmetic, or the middle of a URL.
            if !base.contains(['/', '\\', ':', '+', '-', '.', '_'])
                || term.text.eq_ignore_ascii_case(base)
            {
                found = Some((end + base.len(), term.text));
            }
        }
        if base.len() != word.len()
            || token.ends_with(['\n', '\r'])
            || base.contains(['/', '\\', ':', '+', '-', '.', '_'])
        {
            break;
        }
        end += token.len();
    }
    found
}

/// Join a recognizer's false stop after a dangling function word. Preserve
/// explicit line breaks, questions, abbreviations and technical identifiers.
pub fn join_pauses(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut join = false;
    for token in raw.split_inclusive(char::is_whitespace) {
        let word = token.trim_end();
        let suffix = &token[word.len()..];
        if join
            && word.starts_with(|c: char| c.is_ascii_uppercase())
            && !word.chars().skip(1).any(char::is_uppercase)
            && word != "I"
        {
            out.push((word.as_bytes()[0] as char).to_ascii_lowercase());
            out.push_str(&word[1..]);
        } else {
            out.push_str(word);
        }
        join = !suffix.is_empty()
            && !suffix.contains(['\r', '\n'])
            && matches!(
                word,
                "the."
                    | "and."
                    | "or."
                    | "with."
                    | "to."
                    | "of."
                    | "for."
                    | "from."
                    | "because."
                    | "into."
                    | "a."
            );
        if join {
            out.pop();
        }
        out.push_str(suffix);
    }
    out
}
#[test]
fn repairs_incomplete_phrases() {
    assert_eq!(
        join_pauses("Work with. The API. Done. Next."),
        "Work with the API. Done. Next."
    );
    assert_eq!(
        join_pauses("One of. OpenRouter's models"),
        "One of OpenRouter's models"
    );
    assert_eq!(join_pauses("Let it go.\nDone."), "Let it go.\nDone.");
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
    correct_terms(&layout(raw, style, screen), &screen.terms)
}

pub fn dictation(
    raw: &str,
    style: CleanupStyle,
    screen: &ScreenContext,
    prefs: &Preferences,
) -> String {
    if style == CleanupStyle::Raw {
        return apply_local(raw, style);
    }
    rewrite_dictation(&layout(raw, style, screen), screen, prefs)
}

pub fn rewrite_dictation(raw: &str, screen: &ScreenContext, prefs: &Preferences) -> String {
    rewrite(raw, &screen.terms, Some(prefs))
}

fn layout(raw: &str, style: CleanupStyle, screen: &ScreenContext) -> String {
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
    lines.join("\n")
}

/// Apply the longest complete phrase once. Replacements are literal and
/// local, so a snippet never becomes part of a subsequent cleanup prompt.
pub fn personalize(input: &str, prefs: &Preferences) -> String {
    rewrite(input, &[], Some(prefs))
}

// Explicit entries take precedence over inferred spellings. Write each
// replacement straight to output so it can never trigger a second expansion.
fn rewrite(input: &str, terms: &[String], prefs: Option<&Preferences>) -> String {
    let terms: Vec<_> = terms
        .iter()
        .map(|t| Term {
            text: t,
            key: normalized(t),
            alias: numeric_alias(t),
        })
        .collect();
    let mut rules: Vec<_> = prefs
        .into_iter()
        .flat_map(|p| {
            p.snippets
                .iter()
                .chain(&p.dictionary)
                .chain(&p.built_in_words)
        })
        .map(|p| (p.spoken.trim().to_lowercase(), p.written.as_str()))
        .filter(|(s, _)| !s.is_empty())
        .collect();
    if rules.is_empty() && terms.is_empty() {
        return input.into();
    }
    rules.sort_by_key(|(s, _)| std::cmp::Reverse(s.len()));
    // Only scan phrases with the same initial. Long live drafts reuse this
    // index for every word, preserving longest-first and personal precedence.
    let mut by_first = std::collections::HashMap::<char, Vec<_>>::new();
    for (key, value) in &rules {
        if let Some(first) = key.chars().next() {
            by_first.entry(first).or_default().push((key, *value));
        }
    }
    let mut output = String::with_capacity(input.len());
    let mut tail = input;
    let mut boundary = true;
    let word = |c: char| c.is_alphanumeric() || c == '_';
    while let Some(first) = tail.chars().next() {
        if boundary && !first.is_whitespace() {
            if let Some((phrase, replacement)) = by_first
                .get(&first.to_lowercase().next().unwrap_or(first))
                .into_iter()
                .flatten()
                .find(|(s, _)| {
                    tail.get(..s.len()).is_some_and(|v| {
                        v.eq_ignore_ascii_case(s)
                            || (!v.is_ascii() && v.to_lowercase() == s.as_str())
                    }) && {
                        // A spelling rule for "api" must not rename api.ts,
                        // api_key, api/v1 or api@example.com.
                        let suffix = &tail[s.len()..];
                        !suffix.starts_with(word)
                            && !suffix.starts_with(['@', '/', '\\'])
                            && !suffix.starts_with("://")
                            && !suffix
                                .strip_prefix('.')
                                .is_some_and(|next| next.starts_with(word))
                    }
                })
            {
                output.push_str(replacement);
                tail = &tail[phrase.len()..];
                if replacement.ends_with(['.', '?', '!']) && tail.starts_with('.') {
                    tail = &tail[1..];
                }
                boundary = false;
                continue;
            }
            if word(first) {
                if let Some((n, replacement)) = screen_match(tail, &terms) {
                    output.push_str(replacement);
                    tail = &tail[n..];
                    boundary = false;
                    continue;
                }
            }
        }
        output.push(first);
        tail = &tail[first.len_utf8()..];
        boundary = !word(first) && !matches!(first, '@' | '/' | '\\' | '.' | '#');
    }
    output
}

#[test]
fn phrases_are_whole_longest_and_non_recursive() {
    use platform_win::preferences::{Phrase, Preferences};
    let mut p = Preferences::default();
    let rule = |a: &str, b: &str| Phrase {
        spoken: a.into(),
        written: b.into(),
    };
    assert_eq!(
        personalize(
            "api.ts api_key api/v1 api@example.com https://api.example.com api.",
            &p
        ),
        "api.ts api_key api/v1 api@example.com https://api.example.com API."
    );
    p.dictionary.push(rule("sable", "SABLE"));
    p.snippets.push(rule("sable signature", "Best,\nSable."));
    assert_eq!(
        personalize("Sable signature. Sables, sable!", &p),
        "Best,\nSable. Sables, SABLE!"
    );
}

#[cfg(test)]
mod tests {
    #[test]
    fn names_rules_and_snippets_have_one_order_of_precedence() {
        let mut prefs = Preferences::default();
        let sc = ScreenContext {
            terms: vec![
                "ElevenLabs".into(),
                "SevenRooms".into(),
                "OpenRouter".into(),
            ],
            ..Default::default()
        };
        assert_eq!(
            dictation(
                "use 11 labs and open router",
                CleanupStyle::Clean,
                &Default::default(),
                &prefs
            ),
            "Use ElevenLabs and OpenRouter"
        );
        prefs.built_in_words.clear();
        assert_eq!(
            dictation(
                "use 11 labs",
                CleanupStyle::Clean,
                &Default::default(),
                &prefs
            ),
            "Use 11 labs"
        );
        assert_eq!(
            correct_terms("“11 labs” and 7 rooms’ 11 items. 11\nlabs", &sc.terms),
            "“ElevenLabs” and SevenRooms’ 11 items. 11\nlabs"
        );
        assert_eq!(
            correct_terms("11 labs's tests & 11 labs.io", &sc.terms),
            "ElevenLabs's tests & 11 labs.io"
        );
        prefs.dictionary.push(platform_win::preferences::Phrase {
            spoken: "11 labs".into(),
            written: "Example".into(),
        });
        prefs.snippets.push(platform_win::preferences::Phrase {
            spoken: "my sign off".into(),
            written: "Best,\n11 labs".into(),
        });
        prefs.built_in_words = platform_win::preferences::built_in_words();
        assert_eq!(
            dictation("11 labs, my sign off", CleanupStyle::Clean, &sc, &prefs),
            "Example, Best,\n11 labs"
        );
        assert_eq!(
            dictation("11 labs, my sign off", CleanupStyle::Raw, &sc, &prefs),
            "11 labs, my sign off"
        );
        assert_eq!(
            dictation("hey, can we chat?", CleanupStyle::Casual, &sc, &prefs),
            "Hey, can we chat?"
        );
        assert_eq!(
            dictation("sounds good.", CleanupStyle::Casual, &sc, &prefs),
            "Sounds good"
        );
        assert_eq!(
            dictation(
                "std::env::var foo_bar ./some/path.rs",
                CleanupStyle::Code,
                &sc,
                &prefs
            ),
            "std::env::var foo_bar ./some/path.rs"
        );
    }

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
    fn meaningful_repetition_and_negation_survive() {
        assert_eq!(
            apply_local(
                "ummm I I th- think that that ER had had very very few cases.",
                CleanupStyle::Clean
            ),
            "I think that that ER had had very very few cases."
        );
        assert!(!preserves_intent("do not remove this", "remove this"));
        assert!(!preserves_intent(
            "we might launch if approved",
            "we launch"
        ));
        assert_eq!(
            apply_local(
                "We literally need the word actually.",
                CleanupStyle::Concise
            ),
            "We literally need the word actually."
        );
        assert!(apply_local(
            "what kind of file do you know about?",
            CleanupStyle::Concise
        )
        .contains("kind of file do you know"));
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
    fn prompts_and_labels_exist_for_all_styles() {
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
