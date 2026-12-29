//! Dictation styles, local formatting and word corrections shared by live and final text.

use crate::context::{AppStyle, ScreenContext};
mod changes;
mod facts;
mod guard;
mod lists;
mod marks;
mod points;
mod prompt;
mod review;
mod revision;
pub(crate) use review::Review;
pub(crate) use revision::{check_edit, concern, reviewed, without_commentary};
mod speech;
mod tokens;
mod tongue;
pub use guard::{accepts, keeps_what_was_said, numbers_kept, preserves_intent, unwrapped};
use platform_win::preferences::{CleanupStrength, CleanupStyle, Preferences};
pub use prompt::{cleanup_prompt, prompt_for, POLISH};
pub(crate) use prompt::{EDIT, REVIEW, VERDICT};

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
            | CleanupStyle::ConciseCode
            | CleanupStyle::Notes
            | CleanupStyle::Casual
            | CleanupStyle::Formal
    )
}

/// Whether a Default dictation is long enough for the model to find a
/// false start or a repeated point in it. A short reply has neither, and
/// lands at once.
pub fn polishable(text: &str) -> bool {
    text.split_whitespace()
        .filter(|w| w.contains(char::is_alphanumeric))
        .count()
        >= 8
}

/// The instruction a bare "polish this" stands for in Edit, so a selection
/// gets the same care a dictation does. `None` for any other instruction,
/// which is carried out as spoken.
pub fn polish_request(spoken: &str) -> Option<&'static str> {
    let said: String = spoken
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || c.is_whitespace())
        .collect();
    let words: Vec<&str> = said
        .split_whitespace()
        .filter(|w| !matches!(*w, "please" | "can" | "could" | "you" | "just" | "now"))
        .collect();
    let (verb, rest) = words.split_first()?;
    let verb_ok = matches!(
        *verb,
        "polish" | "proofread" | "tidy" | "clean" | "fix" | "tighten" | "smooth"
    );
    // "Polish", "polish this up", "clean up the text": the verb, then only
    // words that point at the selection. Anything more is a real request.
    let pointing = rest.iter().all(|w| {
        matches!(
            *w,
            "this"
                | "that"
                | "it"
                | "the"
                | "my"
                | "up"
                | "text"
                | "selection"
                | "selected"
                | "paragraph"
                | "sentence"
                | "message"
                | "writing"
                | "wording"
                | "draft"
                | "out"
        )
    });
    (verb_ok && pointing && rest.len() <= 4).then_some(POLISH)
}

const FILLERS: &[&str] = &[
    "um", "umm", "uh", "uhh", "uhm", "er", "erm", "ah", "ahh", "hmm", "hm",
];

const CONCISE_HEDGES: &[&str] = &["basically", "actually"];

fn strip_edge_punct(tok: &str) -> &str {
    tok.trim_matches(|c: char| matches!(c, ',' | '.' | ';' | ':' | '!' | '?'))
}

fn is_filler(tok: &str) -> bool {
    let core = strip_edge_punct(tok);
    if core.is_empty() {
        return false;
    }
    if core.len() <= 3 && core.bytes().all(|b| b.is_ascii_uppercase()) {
        return false;
    }
    if FILLERS.iter().any(|f| core.eq_ignore_ascii_case(f)) {
        return true;
    }
    let b = core.as_bytes();
    b.len() > 2
        && b.len() <= 10
        && b[0].eq_ignore_ascii_case(&b'u')
        && (b[1..].iter().all(|c| c.eq_ignore_ascii_case(&b'h'))
            || b[1..].iter().all(|c| c.eq_ignore_ascii_case(&b'm')))
}

fn is_hedge(tok: &str) -> bool {
    let core = strip_edge_punct(tok);
    !core.is_empty() && CONCISE_HEDGES.iter().any(|h| core.eq_ignore_ascii_case(h))
}

fn collapse_whitespace(raw: &str) -> String {
    let trimmed = raw.trim();
    let mut out = String::with_capacity(trimmed.len());
    let mut prev_space = false;
    for ch in trimmed.chars() {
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
    let end = out.trim_end().len();
    out.truncate(end);
    out
}

fn fix_punctuation_spacing(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if matches!(ch, ',' | '.' | '?' | '!' | ';' | ':') && out.ends_with(' ') {
            out.pop();
        }
        if matches!(ch, ',' | ';' | ':' | '.' | '?' | '!')
            && out.ends_with(ch)
            && !(ch == '.' && chars.peek() == Some(&'.'))
        {
            continue;
        }
        out.push(ch);
    }
    out
}

/// "5 p.m.", "e.g." and "Dr." end in a period and end no sentence.
fn abbreviated(word: &str) -> bool {
    let Some(core) = word
        .trim_start_matches(|c: char| !c.is_alphanumeric())
        .strip_suffix('.')
    else {
        return false;
    };
    let dotted = core.contains('.') && core.split('.').all(|p| p.chars().count() == 1);
    dotted && !core.contains(|c: char| c.is_ascii_digit())
        || ["dr", "mr", "mrs", "ms", "vs", "etc", "approx", "st"]
            .iter()
            .any(|a| core.eq_ignore_ascii_case(a))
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
            // A trailing "..." or "p.m." leaves the next word as it was said.
            if ch == ' ' && cap_next && out.ends_with('.') {
                let word = &out[out.rfind([' ', '\n']).map_or(0, |i| i + 1)..];
                cap_next = !(word.ends_with("..") || abbreviated(word));
            }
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

fn dup_word_key(core: &str) -> Option<&'static str> {
    if !(1..=6).contains(&core.len()) || !core.is_ascii() {
        return None;
    }
    // Words that never stand next to themselves on purpose. "That that",
    // "had had", "is is", "in in", "very very" and "no no" can.
    const WORDS: &[&str] = &[
        "i", "we", "you", "he", "she", "they", "it", "the", "a", "an", "my", "our", "your", "and",
        "but", "or", "if", "of", "for", "from", "with", "at", "are", "was", "please", "can",
        "could", "would", "should", "to", "any", "some", "this", "i'm", "i'll", "i've", "it's",
        "we're", "we'll", "don't", "didn't",
    ];
    WORDS
        .iter()
        .copied()
        .find(|&w| core.eq_ignore_ascii_case(w))
}

/// "S-s-send" and "th-think" as one word. "Re-read" and "T-test" are whole:
/// the opening a stammer repeats has no vowel, and a single letter counts
/// only where it was said more than once.
fn without_stammer(tok: &str) -> &str {
    let Some(cut) = tok.find('-') else {
        return tok;
    };
    let head = &tok[..cut];
    if !(1..=2).contains(&head.len())
        || !head.bytes().all(|b| b.is_ascii_alphabetic())
        || head.bytes().any(|b| b"aeiouAEIOU".contains(&b))
    {
        return tok;
    }
    let mut rest = &tok[cut + 1..];
    let mut times = 1;
    while let Some(next) = rest
        .get(..head.len())
        .filter(|h| h.eq_ignore_ascii_case(head))
        .and_then(|_| rest[head.len()..].strip_prefix('-'))
    {
        rest = next;
        times += 1;
    }
    let same = rest.len() > head.len()
        && rest
            .get(..head.len())
            .is_some_and(|h| h.eq_ignore_ascii_case(head))
        && rest
            .bytes()
            .all(|b| !matches!(b, b'-' | b'_' | b'/' | b'0'..=b'9'));
    if same && (times > 1 || head.len() == 2) {
        rest
    } else {
        tok
    }
}

fn tidy_words(input: &str, drop_hedges: bool, preserve_case: bool) -> String {
    use std::borrow::Cow;
    let collapsed = collapse_whitespace(input);
    let mut kept: Vec<Cow<'_, str>> = Vec::new();
    let mut last_core: Option<&'static str> = None;
    let mut foreign = None;

    let mut tokens = collapsed.split(' ').peekable();
    while let Some(raw_tok) = tokens.next() {
        if raw_tok.is_empty() {
            continue;
        }
        if drop_hedges
            && is_hedge(raw_tok)
            && (kept.is_empty()
                || raw_tok.ends_with(',')
                || matches!(last_core, Some("should" | "could" | "would")))
        {
            continue;
        }
        let mut tok: Cow<'_, str> = Cow::Borrowed(without_stammer(raw_tok));
        // Only repair marked fragments that restart the same word.
        while kept.last().is_some_and(|word| {
            word.strip_suffix('-').is_some_and(|frag| {
                !frag.is_empty()
                    && frag.len() <= 3
                    && frag.bytes().all(|b| b.is_ascii_alphabetic())
                    && tok
                        .get(..frag.len())
                        .is_some_and(|head| head.eq_ignore_ascii_case(frag))
            })
        }) {
            kept.pop();
            // "We w- we": the word before the fragment is the one said again.
            last_core = kept
                .last()
                .and_then(|word| dup_word_key(strip_edge_punct(word)));
        }
        // Standalone lowercase "i" -> "I" (except in Code style).
        if !preserve_case {
            if tok == "i" {
                if !*foreign.get_or_insert_with(|| tongue::foreign(input)) {
                    tok = Cow::Borrowed("I");
                }
            } else if let Some(rest) = tok.strip_prefix("i'") {
                tok = Cow::Owned(format!("I'{rest}"));
            }
        }
        // Collapse immediate consecutive duplicate words ("we we" -> "we").
        let core = dup_word_key(strip_edge_punct(&tok));
        if core.is_some()
            && core == last_core
            && !tok.ends_with(['.', ',', '!', '?', ';', ':'])
            && kept
                .last()
                .is_some_and(|prev| !prev.ends_with(['.', '!', '?', ',', ';', ':']))
            // "I tell you you don't" and "got to it it was" are two clauses.
            && (!matches!(core, Some("you" | "it"))
                || kept.len() < 2
                || kept[kept.len() - 2].ends_with(['.', '!', '?', ',', ';', ':'])
                || ["and", "but", "so", "that", "if", "when", "because", "think", "then"]
                    .iter()
                    .any(|w| kept[kept.len() - 2].eq_ignore_ascii_case(w)))
            // "My my my, that is a big dog" ends on a mark and is meant.
            && !tokens.peek().is_some_and(|next| {
                next.ends_with(['.', '!', '?', ',']) && dup_word_key(strip_edge_punct(next)) == core
            })
        {
            continue;
        }
        last_core = core;
        kept.push(tok);
    }

    let mut joined_raw = String::with_capacity(collapsed.len());
    for (idx, word) in kept.iter().enumerate() {
        if idx > 0 {
            joined_raw.push(' ');
        }
        joined_raw.push_str(word);
    }
    if preserve_case && !drop_hedges {
        return joined_raw;
    }
    let joined = fix_punctuation_spacing(&joined_raw);
    let cleaned = if drop_hedges {
        let hedged = remove_phrase_hedges(&joined);
        fix_punctuation_spacing(&collapse_whitespace(&hedged))
    } else if joined.contains("..") {
        fix_punctuation_spacing(&joined)
    } else {
        joined
    };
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

/// A model's answer as far as it can be used for a Default dictation: whole
/// where it keeps everything that was said, without its faulty sentences
/// where only some do, and not at all otherwise.
pub fn accepted(said: &str, answer: &str, strength: CleanupStrength) -> Option<String> {
    let answer = unwrapped(said, answer);
    if accepts(said, answer, strength) {
        return Some(answer.to_owned());
    }
    guard::patched(said, answer, strength)
}

/// A polished selection, held to the same checks and still in the space it
/// was selected with.
pub fn polished(selection: &str, answer: &str) -> Option<String> {
    let text = selection.trim();
    let better = accepted(text, answer, CleanupStrength::Thorough)?;
    let from = selection.len() - selection.trim_start().len();
    Some(format!(
        "{}{better}{}",
        &selection[..from],
        &selection[from + text.len()..]
    ))
}

/// A dictation as the local rules lay it out, before the model polishes it:
/// spoken punctuation becomes marks, and a take that carries on a sentence
/// already on screen keeps its small first letter. Holds no snippet or
/// personal spelling, which never go to a model.
pub fn laid_out(
    raw: &str,
    style: CleanupStyle,
    screen: &ScreenContext,
    prefs: &Preferences,
) -> String {
    if style == CleanupStyle::Raw {
        return apply_local(raw, style);
    }
    let mut text = layout(
        &prepare(raw, style, prefs),
        style,
        screen,
        prefs.spoken_lists || style == CleanupStyle::Notes,
    );
    if (style.coding() || !screen.permits_lines()) && command_line(&text) {
        text = long_options(&text);
    }
    // A terminal line, code or a sentence that is still open on screen gets
    // no marks the speaker did not say.
    if !screen.continues()
        && screen.style != AppStyle::Technical
        && matches!(
            style,
            CleanupStyle::Clean
                | CleanupStyle::Concise
                | CleanupStyle::Formal
                | CleanupStyle::Casual
        )
    {
        let stops = screen.style == AppStyle::Neutral && style != CleanupStyle::Casual;
        marks::finish(&mut text, stops);
    }
    if !screen.permits_lines() {
        return platform_win::insert::one_line(&text);
    }
    if !screen.continues() {
        text = lists::paragraphs(text);
    }
    text
}

/// The polished text with its first word's capitals as the local rules set
/// them. A model starts every text with a capital, and a take that continues
/// a sentence must not.
pub fn keep_opening(local: &str, polished: &str) -> String {
    let first = |s: &str| {
        let s = s.trim_start();
        s.split(|c: char| !c.is_alphanumeric() && c != '\'')
            .next()
            .unwrap_or("")
            .to_owned()
    };
    let (a, b) = (first(local), first(polished));
    let opening = if a.eq_ignore_ascii_case(&b) {
        a
    } else {
        // The first word went. The one that opens now was said in small
        // letters, and a small opening means the sentence goes on.
        let small = b.to_lowercase();
        let on = a.starts_with(char::is_lowercase)
            && !a.contains(char::is_uppercase)
            && local
                .split(|c: char| !c.is_alphanumeric() && c != '\'')
                .any(|w| w == small);
        if on {
            small
        } else {
            return polished.into();
        }
    };
    if opening.is_empty() || opening == b {
        return polished.into();
    }
    let lead = polished.len() - polished.trim_start().len();
    format!(
        "{}{opening}{}",
        &polished[..lead],
        &polished[lead + b.len()..]
    )
}

pub(super) fn command_line(s: &str) -> bool {
    let first = s.split_whitespace().next().unwrap_or_default();
    !s.contains(['\n', '\r'])
        && (matches!(
            first.to_ascii_lowercase().as_str(),
            "git"
                | "rm"
                | "cp"
                | "mv"
                | "ls"
                | "curl"
                | "npm"
                | "npx"
                | "yarn"
                | "pnpm"
                | "node"
                | "python"
                | "python3"
                | "pip"
                | "cargo"
                | "rustc"
                | "dotnet"
                | "docker"
                | "go"
                | "deno"
                | "bun"
                | "cmake"
                | "java"
                | "code"
        ) || first.ends_with(".exe")
            || first.starts_with("./")
            || first.starts_with(".\\"))
}

fn long_options(s: &str) -> String {
    if s.contains('"') || s.starts_with("git commit dash m ") {
        return s.to_owned();
    }
    let words = s.split_whitespace().collect::<Vec<_>>();
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() {
        if i + 2 < words.len()
            && words[i].eq_ignore_ascii_case("dash")
            && words[i + 1].eq_ignore_ascii_case("dash")
            && words[i + 2].starts_with(char::is_alphabetic)
            && words[i + 2]
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        {
            let mut flag = format!("--{}", words[i + 2]);
            i += 3;
            while i + 1 < words.len()
                && words[i] == "dash"
                && words[i + 1] != "dash"
                && words[i + 1].chars().all(|c| c.is_ascii_alphanumeric())
            {
                flag.push('-');
                flag.push_str(words[i + 1]);
                i += 2;
            }
            out.push(flag);
        } else if i + 1 < words.len()
            && words[i] == "dash"
            && words[i + 1].len() == 1
            && words[i + 1].starts_with(char::is_alphabetic)
        {
            out.push(format!("-{}", words[i + 1]));
            i += 2;
        } else {
            out.push(words[i].to_owned());
            i += 1;
        }
    }
    out.join(" ")
}

fn format_code_spoken_tokens(s: &str) -> String {
    // Quote only a plain spoken message, never shell syntax or more flags.
    let prefix = "git commit dash m ";
    if s.get(..prefix.len())
        .is_some_and(|p| p.eq_ignore_ascii_case(prefix))
    {
        let message = &s[prefix.len()..];
        if !message.is_empty()
            && message
                .chars()
                .all(|c| c.is_alphanumeric() || " .,_'’".contains(c))
        {
            return format!("git commit -m \"{message}\"");
        }
    }
    // An announced sequence is prose even when dictated at a shell.
    let mut out = if s.split_once(", first ").is_some_and(|(lead, _)| {
        lead.ends_with(" things") || lead.ends_with(" steps") || lead.ends_with(" questions")
    }) {
        lists::capital(s)
    } else {
        s.to_owned()
    };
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
    style_words(&repaired(raw, style, PLAIN_RULES), style)
}

fn style_words(raw: &str, style: CleanupStyle) -> String {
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
        CleanupStyle::Notes => tidy_words(raw, false, false),
        CleanupStyle::Code | CleanupStyle::ConciseCode => {
            format_code_spoken_tokens(&tidy_words(raw, false, true))
        }
    }
}

fn push_normalized(out: &mut String, word: &str) {
    if word.is_ascii() {
        for &b in word.as_bytes() {
            if b.is_ascii_alphanumeric() {
                out.push(b.to_ascii_lowercase() as char);
            }
        }
    } else {
        for ch in word.chars().filter(|c| c.is_alphanumeric()) {
            for low in ch.to_lowercase() {
                out.push(low);
            }
        }
    }
}

fn normalized(word: &str) -> String {
    let mut out = String::with_capacity(word.len());
    push_normalized(&mut out, word);
    out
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
    rewrite(raw, terms, None, false)
}

struct Term<'a> {
    text: &'a str,
    key: String,
    alias: Option<String>,
}

fn screen_match<'a>(tail: &str, terms: &[Term<'a>], key: &mut String) -> Option<(usize, &'a str)> {
    if terms.is_empty() {
        return None;
    }
    // The symbol belongs to the spelling. Consume the spoken prefix
    // together with the term, never a bare prefix on its own.
    for (spoken, sign) in [
        ("dash dash ", "--"),
        ("dash ", "-"),
        ("dot ", "."),
        ("slash ", "/"),
        ("underscore ", "_"),
        ("at ", "@"),
    ] {
        if let Some(rest) = tail
            .get(spoken.len()..)
            .filter(|_| tail[..spoken.len()].eq_ignore_ascii_case(spoken))
        {
            if let Some((len, term)) = bare_match(rest, terms, key) {
                if term.starts_with(sign) {
                    return Some((spoken.len() + len, term));
                }
            }
        }
    }
    bare_match(tail, terms, key)
}

fn bare_match<'a>(tail: &str, terms: &[Term<'a>], key: &mut String) -> Option<(usize, &'a str)> {
    key.clear();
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
        push_normalized(key, base);
        let exact = terms
            .iter()
            .find(|t| t.key == *key || t.alias.as_deref() == Some(key.as_str()));
        let candidate = exact.or_else(|| {
            let mut near = terms
                .iter()
                .filter(|t| close(&t.key, key) && t.text.chars().skip(1).any(char::is_uppercase));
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

/// The rules where no settings are at hand: the default strength, and no
/// sentence joined to the next.
const PLAIN_RULES: speech::Rules = speech::Rules {
    smooth: false,
    strength: CleanupStrength::Balanced,
};

/// Join only interrupted thoughts, without crossing an explicit line break.
pub fn join_pauses(raw: &str) -> String {
    speech::repair(
        raw,
        speech::Rules {
            smooth: true,
            ..PLAIN_RULES
        },
    )
}

/// The take without its speech habits, before it is laid out.
pub(crate) fn prepare(raw: &str, style: CleanupStyle, prefs: &Preferences) -> String {
    repaired(
        raw,
        style,
        speech::Rules {
            smooth: prefs.smooth_pauses,
            strength: prefs.cleanup_strength,
        },
    )
}

fn repaired(raw: &str, style: CleanupStyle, rules: speech::Rules) -> String {
    if style == CleanupStyle::Raw {
        return raw.into();
    }
    speech::repair(raw, rules)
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
/// One local pass for partial hypotheses, spoken questions and AI fallback.
pub fn format(raw: &str, style: CleanupStyle, screen: &ScreenContext) -> String {
    if style == CleanupStyle::Raw {
        return apply_local(raw, style);
    }
    correct_terms(
        &layout(&repaired(raw, style, PLAIN_RULES), style, screen, false),
        &screen.terms,
    )
}

/// A finished take as the local rules write it.
pub fn dictation(
    raw: &str,
    style: CleanupStyle,
    screen: &ScreenContext,
    prefs: &Preferences,
) -> String {
    if style == CleanupStyle::Raw {
        return apply_local(raw, style);
    }
    finish_dictation(&laid_out(raw, style, screen, prefs), style, screen, prefs)
}

pub(crate) fn finish_dictation(
    raw: &str,
    style: CleanupStyle,
    screen: &ScreenContext,
    prefs: &Preferences,
) -> String {
    let mut direct = raw.to_owned();
    if matches!(style, CleanupStyle::ConciseCode | CleanupStyle::Concise) && !screen.continues() {
        direct = revision::direct(raw);
    }
    if prefs.spoken_lists && screen.permits_lines() && !screen.continues() {
        if style == CleanupStyle::Notes {
            direct = lists::notes(&direct);
        }
        if style == CleanupStyle::ConciseCode {
            if let Some(list) = with_lists(&direct) {
                direct = list;
            }
        }
    }
    spelled(&direct, style, screen, prefs)
}

/// The words so far, while the speaker is still talking. Only a finished
/// take gets its last mark and its lists, so neither comes and goes on
/// screen as words arrive.
pub fn dictation_so_far(
    raw: &str,
    style: CleanupStyle,
    screen: &ScreenContext,
    prefs: &Preferences,
) -> String {
    if style == CleanupStyle::Raw {
        return apply_local(raw, style);
    }
    let input = prepare(raw, style, prefs);
    spelled(&layout(&input, style, screen, false), style, screen, prefs)
}

pub fn rewrite_dictation(raw: &str, screen: &ScreenContext, prefs: &Preferences) -> String {
    spelled(raw, CleanupStyle::Clean, screen, prefs)
}

pub(crate) fn spelled(
    raw: &str,
    style: CleanupStyle,
    screen: &ScreenContext,
    prefs: &Preferences,
) -> String {
    let coding = style.coding()
        || matches!(
            screen.app.to_ascii_lowercase().trim_end_matches(".exe"),
            "t3 code" | "t3code" | "claude" | "codex" | "chatgpt" | "cursor"
        );
    let written = rewrite(raw, &screen.terms, Some(prefs), coding);
    if screen.permits_lines() {
        written
    } else {
        platform_win::insert::one_line(&written)
    }
}

fn layout_line(
    line: &str,
    i: usize,
    continued: bool,
    style: CleanupStyle,
    screen: &ScreenContext,
) -> String {
    if style == CleanupStyle::Clean && (screen.style == AppStyle::Technical || i == 0 && continued)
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
        style_words(line, style)
    }
}

fn layout(raw: &str, style: CleanupStyle, screen: &ScreenContext, lists: bool) -> String {
    if style == CleanupStyle::Raw {
        return apply_local(raw, style);
    }
    let continued = screen.continues();
    // A new line runs a command in a terminal, and a list cannot start in
    // the middle of a sentence.
    let lists = lists && !continued && screen.permits_lines();
    let style = if style == CleanupStyle::Clean && screen.style == AppStyle::Email {
        CleanupStyle::Email
    } else {
        style
    };
    let mut spoken = String::with_capacity(raw.len() + 8);
    for (i, line) in raw.split('\n').enumerate() {
        if i > 0 {
            spoken.push('\n');
        }
        spoken.push_str(&marks::spoken(line));
    }
    if lists {
        if let Some(laid) = with_lists(&spoken) {
            spoken = laid;
        }
        if style == CleanupStyle::Notes {
            spoken = lists::notes(&spoken);
        }
    }
    if !spoken.contains('\n') {
        return if spoken.is_empty() {
            String::new()
        } else {
            layout_line(&spoken, 0, continued, style, screen)
        };
    }
    let mut out = String::with_capacity(spoken.len());
    for (i, line) in spoken.lines().enumerate() {
        if i > 0 {
            out.push('\n');
        }
        // An item is one line of a list in every style: a note's bullets, an
        // email's greeting and a message's last period are not for it.
        let item = lists.then(|| lists::item(line)).flatten();
        match item {
            Some((mark, item)) if style == CleanupStyle::Notes => {
                out.push_str(mark);
                out.push_str(&tidy_words(item, false, false));
            }
            // The line that introduces a list is no point of its own.
            None if lists && style == CleanupStyle::Notes && line.ends_with(':') => {
                out.push_str(&tidy_words(line, false, false));
            }
            Some((mark, item)) => {
                out.push_str(mark);
                let item_style = if style.coding() {
                    style
                } else {
                    CleanupStyle::Clean
                };
                out.push_str(&layout_line(item, 0, false, item_style, screen));
            }
            None => out.push_str(&layout_line(line, i, continued, style, screen)),
        }
    }
    out
}

fn with_lists(text: &str) -> Option<String> {
    let mut found = false;
    let lines: Vec<_> = text
        .split('\n')
        .map(
            |line| match lists::lay_out(line).or_else(|| lists::implicit(line)) {
                Some(laid) => {
                    found = true;
                    std::borrow::Cow::Owned(laid)
                }
                None => line.into(),
            },
        )
        .collect();
    found.then(|| lines.join("\n"))
}

/// Apply the longest complete phrase once. Replacements are literal and
/// local, so a snippet never becomes part of a subsequent cleanup prompt.
pub fn personalize(input: &str, prefs: &Preferences) -> String {
    rewrite(input, &[], Some(prefs), false)
}

struct CompiledRules {
    /// Length-prefixed exact bytes of `snippets`, `dictionary`, and `built_in_words`
    /// stored contiguously for fast cache validation without pointer chasing.
    signature: Vec<u8>,
    ascii: Box<[Vec<(String, String)>; 128]>,
    non_ascii: std::collections::HashMap<char, Vec<(String, String)>>,
    has_rules: bool,
}

impl CompiledRules {
    fn encode_phrases(out: &mut Vec<u8>, list: &[platform_win::preferences::Phrase]) {
        out.extend_from_slice(&(list.len() as u32).to_le_bytes());
        for p in list {
            out.extend_from_slice(&(p.spoken.len() as u32).to_le_bytes());
            out.extend_from_slice(p.spoken.as_bytes());
            out.extend_from_slice(&(p.written.len() as u32).to_le_bytes());
            out.extend_from_slice(p.written.as_bytes());
        }
    }

    fn matches(&self, prefs: &Preferences) -> bool {
        let mut cursor = self.signature.as_slice();
        let mut check = |list: &[platform_win::preferences::Phrase]| -> bool {
            let Some((len_bytes, rest)) = cursor.split_at_checked(4) else {
                return false;
            };
            if u32::from_le_bytes(len_bytes.try_into().unwrap()) as usize != list.len() {
                return false;
            }
            cursor = rest;
            for p in list {
                let s = p.spoken.as_bytes();
                let w = p.written.as_bytes();
                let need = 4 + s.len() + 4 + w.len();
                if cursor.len() < need {
                    return false;
                }
                if u32::from_le_bytes(cursor[..4].try_into().unwrap()) as usize != s.len()
                    || &cursor[4..4 + s.len()] != s
                {
                    return false;
                }
                let off = 4 + s.len();
                if u32::from_le_bytes(cursor[off..off + 4].try_into().unwrap()) as usize != w.len()
                    || &cursor[off + 4..need] != w
                {
                    return false;
                }
                cursor = &cursor[need..];
            }
            true
        };
        check(&prefs.snippets)
            && check(&prefs.dictionary)
            && check(&prefs.built_in_words)
            && cursor.is_empty()
    }

    #[inline]
    fn bucket(&self, lead: char) -> Option<&[(String, String)]> {
        if lead.is_ascii() {
            let v = &self.ascii[lead as usize];
            (!v.is_empty()).then_some(v.as_slice())
        } else {
            self.non_ascii.get(&lead).map(Vec::as_slice)
        }
    }
}

static RULES_CACHE: std::sync::Mutex<Option<std::sync::Arc<CompiledRules>>> =
    std::sync::Mutex::new(None);

fn compiled_rules(prefs: &Preferences) -> std::sync::Arc<CompiledRules> {
    if let Ok(guard) = RULES_CACHE.lock() {
        if let Some(cached) = guard.as_ref() {
            if cached.matches(prefs) {
                return std::sync::Arc::clone(cached);
            }
        }
    }
    let mut rules: Vec<(String, String)> = prefs
        .snippets
        .iter()
        .chain(&prefs.dictionary)
        .chain(&prefs.built_in_words)
        .map(|p| (p.spoken.trim().to_lowercase(), p.written.clone()))
        .filter(|(s, _)| !s.is_empty())
        .collect();
    rules.sort_by_key(|(s, _)| std::cmp::Reverse(s.len()));
    let mut ascii: Box<[Vec<(String, String)>; 128]> =
        Box::new(std::array::from_fn(|_| Vec::new()));
    let mut non_ascii = std::collections::HashMap::<char, Vec<(String, String)>>::new();
    let has_rules = !rules.is_empty();
    for (key, value) in rules {
        if let Some(first) = key.chars().next() {
            if first.is_ascii() {
                ascii[first as usize].push((key, value));
            } else {
                non_ascii.entry(first).or_default().push((key, value));
            }
        }
    }
    let mut signature = Vec::new();
    CompiledRules::encode_phrases(&mut signature, &prefs.snippets);
    CompiledRules::encode_phrases(&mut signature, &prefs.dictionary);
    CompiledRules::encode_phrases(&mut signature, &prefs.built_in_words);
    let compiled = std::sync::Arc::new(CompiledRules {
        signature,
        ascii,
        non_ascii,
        has_rules,
    });
    if let Ok(mut guard) = RULES_CACHE.lock() {
        *guard = Some(std::sync::Arc::clone(&compiled));
    }
    compiled
}

/// Only unambiguous spoken spellings. A height or a grade is not an
/// effort setting. Look no farther than the neighbouring clause.
fn developer_term(before: &str, tail: &str, coding: bool) -> Option<(usize, &'static str)> {
    for (spoken, written) in [
        ("node dot js", "Node.js"),
        ("x high", "xhigh"),
        ("x-high", "xhigh"),
        ("xhigh", "xhigh"),
        ("extra high", "xhigh"),
        ("extra-high", "xhigh"),
    ] {
        if !tail
            .get(..spoken.len())
            .is_some_and(|s| s.eq_ignore_ascii_case(spoken))
        {
            continue;
        }
        let rest = &tail[spoken.len()..];
        if rest.starts_with(|c: char| c.is_alphanumeric() || "_-/\\@".contains(c))
            || rest
                .strip_prefix('.')
                .is_some_and(|s| s.starts_with(char::is_alphanumeric))
        {
            continue;
        }
        if written == "xhigh" {
            let boundary = ['.', '\n', '?', '!', ';', ','];
            let left = before.rsplit(boundary).next()?.to_ascii_lowercase();
            let right = rest.split(boundary).next()?.to_ascii_lowercase();
            let before = left.split_whitespace().rev().take(6).map(strip_edge_punct);
            let after = right.split_whitespace().take(4).map(strip_edge_punct);
            let level = |w: &str| matches!(w, "effort" | "reasoning");
            let agent = |w: &str| {
                matches!(
                    w,
                    "agent"
                        | "agents"
                        | "subagent"
                        | "subagents"
                        | "codex"
                        | "model"
                        | "opus"
                        | "sonnet"
                        | "haiku"
                        | "claude"
                        | "gemini"
                        | "gpt"
                )
            };
            let measure = before.clone().take(3).any(|w| {
                matches!(
                    w,
                    "shelf"
                        | "height"
                        | "wall"
                        | "ceiling"
                        | "tall"
                        | "width"
                        | "measures"
                        | "wide"
                        | "pixels"
                        | "inches"
                )
            }) || after.clone().take(3).any(|w| {
                matches!(
                    w,
                    "ceiling"
                        | "ceilings"
                        | "shelf"
                        | "wide"
                        | "tall"
                        | "pixels"
                        | "inches"
                        | "deep"
                        | "priority"
                )
            });
            let dimension = before
                .clone()
                .next()
                .is_some_and(|w| matches!(w, "is" | "are" | "was" | "were"))
                && !before.clone().any(|w| level(w) || agent(w))
                && !after.clone().take(2).any(level);
            if (measure || dimension) && !after.clone().next().is_some_and(level) {
                continue;
            }
            let named =
                before.clone().next() == Some("on") && before.clone().nth(2) == Some("with");
            let set = ["set it to ", "switch it to ", "put it to "]
                .iter()
                .any(|s| left.ends_with(s));
            let context = if spoken.starts_with("extra") {
                if !coding
                    || after.clone().next().is_some_and(|w| {
                        !level(w)
                            && !matches!(w, "and" | "or" | "for" | "on" | "with" | "then" | "but")
                    })
                {
                    continue;
                }
                set && !before
                    .clone()
                    .any(|w| matches!(w, "fan" | "heat" | "volume" | "speed"))
            } else {
                coding || named
            };
            let mode = before.clone().take(4).any(level) || after.clone().take(2).any(level);
            let setting = before
                .clone()
                .next()
                .is_some_and(|w| matches!(w, "at" | "on" | "use" | "to" | "with" | "using"))
                && before.clone().any(agent);
            let subject = after
                .clone()
                .next()
                .is_some_and(|w| agent(w) || matches!(w, "for" | "on" | "with"))
                && after.clone().any(agent);
            if !(mode || setting || subject || context) {
                continue;
            }
        }
        return Some((spoken.len(), written));
    }
    None
}

// Explicit entries take precedence over inferred spellings. Write each
// replacement straight to output so it can never trigger a second expansion.
fn rewrite(input: &str, terms: &[String], prefs: Option<&Preferences>, coding: bool) -> String {
    let mut term_ascii_mask = 0u128;
    let mut term_non_ascii = false;
    let terms: Vec<_> = terms
        .iter()
        .map(|t| {
            let key = normalized(t);
            let alias = numeric_alias(t);
            for s in std::iter::once(key.as_str()).chain(alias.as_deref()) {
                if let Some(c) = s.chars().next() {
                    if c.is_ascii() {
                        term_ascii_mask |= 1u128 << (c as u32);
                    } else {
                        term_non_ascii = true;
                    }
                }
            }
            Term {
                text: t,
                key,
                alias,
            }
        })
        .collect();
    let rules = prefs.map(compiled_rules);
    let has_rules = rules.as_ref().is_some_and(|r| r.has_rules);
    if !has_rules && terms.is_empty() && prefs.is_none() && !coding {
        return input.into();
    }
    let mut output = String::with_capacity(input.len());
    let mut screen_key = String::new();
    let mut tail = input;
    let mut boundary = true;
    let word = |c: char| c.is_alphanumeric() || c == '_';
    while let Some(first) = tail.chars().next() {
        if boundary && !first.is_whitespace() {
            let lead = if first.is_ascii() {
                first.to_ascii_lowercase()
            } else {
                first.to_lowercase().next().unwrap_or(first)
            };
            if let Some((phrase, replacement)) = rules
                .as_ref()
                .and_then(|r| r.bucket(lead))
                .into_iter()
                .flatten()
                .find(|(s, _)| {
                    if tail.len() < s.len() {
                        return false;
                    }
                    let sb = s.as_bytes();
                    let tb = tail.as_bytes();
                    if sb.len() >= 2 && sb[1].is_ascii() && tb[1].to_ascii_lowercase() != sb[1] {
                        return false;
                    }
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
            if word(first)
                && !terms.is_empty()
                && (if lead.is_ascii() {
                    (term_ascii_mask & (1u128 << (lead as u32))) != 0
                        || matches!(lead, '_' | 'd' | 's' | 'a' | 'u')
                } else {
                    term_non_ascii
                })
            {
                if let Some((n, replacement)) = screen_match(tail, &terms, &mut screen_key) {
                    output.push_str(replacement);
                    tail = &tail[n..];
                    boundary = false;
                    continue;
                }
            }
            if (prefs.is_some() || coding) && matches!(lead, 'x' | 'e' | 'n') {
                if let Some((n, spelling)) =
                    developer_term(&input[..input.len() - tail.len()], tail, coding)
                {
                    let key = normalized(spelling);
                    let personal = prefs
                        .and_then(|p| p.dictionary.iter().find(|w| normalized(&w.spoken) == key));
                    let screen = terms.iter().find(|t| t.key == key);
                    output.push_str(
                        personal
                            .map(|p| p.written.as_str())
                            .or_else(|| screen.map(|t| t.text))
                            .unwrap_or(spelling),
                    );
                    tail = &tail[n..];
                    boundary = false;
                    continue;
                }
            }
        }
        output.push(first);
        tail = &tail[first.len_utf8()..];
        boundary = !word(first) && !matches!(first, '@' | '/' | '\\' | '.' | '#' | '-');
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
    fn resumed_dictation_repairs_speech_without_losing_context() {
        let clean = |s| {
            dictation(
                s,
                CleanupStyle::Clean,
                &ScreenContext::default(),
                &Preferences::default(),
            )
        };
        for (spoken, expected) in [
            ("Um, I was going to. I was going to send the draft to. Maya on Friday.", "I was going to send the draft to Maya on Friday."),
            ("We should, you know, we should keep the 12 files until Friday.", "We should keep the 12 files until Friday."),
            ("Please send the please send the final report to Alex.", "Please send the final report to Alex."),
            ("Please review the draft. Please review the draft before noon.", "Please review the draft before noon."),
            ("I think we should. Um. Move the review because. The build isn't ready.", "I think we should move the review because the build isn't ready."),
            ("Can you, uh, can you check with. Alex and. I can call Pat?", "Can you check with Alex and I can call Pat?"),
            ("For the beta, I need to… I need to add retries, but only for the API.", "For the beta, I need to add retries, but only for the API."),
            ("We need to — we need to keep the original. We need to keep the copy.", "We need to keep the original. We need to keep the copy."),
            ("I want to. Actually, I would like to send it to Sam.", "I would like to send it to Sam."),
            ("We cannot ship yet. We cannot ship yet.", "We cannot ship yet."),
            ("I, um, I just wanted to. Check the price.", "I just wanted to check the price."),
            ("For the beta, I was going to… actually, I would like to delay the review until Monday.", "For the beta, I would like to delay the review until Monday."),
            ("On Friday we need to send the send the signed draft to Maya.", "On Friday we need to send the signed draft to Maya."),
            ("It is, you know, a test. We should keep it.", "It is a test. We should keep it."),
            ("I need to, um, send this to Alex.", "I need to send this to Alex."),
            ("Call Pat at 3, no, 4 on Friday.", "Call Pat at 4 on Friday."),
            ("Can we. Can we make it work?", "Can we make it work?"),
            ("I was trying to. Figure out if we can. Use the second draft.", "I was trying to figure out if we can use the second draft."),
            ("For this build, we want to — we would like to add captions.", "For this build, we would like to add captions."),
        ] {
            assert_eq!(clean(spoken),expected,"{spoken}");
        }
    }

    #[test]
    fn repairs_respect_intentional_repetition_boundaries_and_modes() {
        let mut p = Preferences::default();
        let screen = ScreenContext::default();
        for spoken in [
            "I think that that ER had had very very few cases.",
            "Do you know, for certain, who approved it?",
            "Like the last one, keep this quiet.",
            "Do not ship the build. Do not ship the installer.",
            "We need 3 chairs and 3 tables. We might need 4 tomorrow.",
            "Send it to Mia, not Maya. Is that clear?",
            "Who should I talk to? Alex or Sam?",
            "I can. We should leave.",
            "I had to. They insisted.",
            "Send it to.\nAlex will review it.",
            "Bring 12 12-inch rulers.",
            "Please wait! Please wait!",
            "I have 3 kids, no pets.",
            "Can you do that? Can you do that again?",
            "For Maya, I was going to call. Actually, I would like to visit.",
            "I know what you mean. I mean it.",
            "We need the old copy and the new copy.",
            "I think so. We should leave.",
            "We need 3. We need 3 more.",
            "I told her to. She agreed.",
        ] {
            assert_eq!(
                dictation(spoken, CleanupStyle::Clean, &screen, &p),
                spoken,
                "{spoken}"
            );
        }
        p.smooth_pauses = false;
        assert_eq!(
            dictation("Work with. The API.", CleanupStyle::Clean, &screen, &p),
            "Work with. The API."
        );
        p.smooth_pauses = true;
        assert_eq!(
            dictation("um we need to. We need to", CleanupStyle::Raw, &screen, &p),
            "um we need to. We need to"
        );
        assert_eq!(
            dictation(
                "foo foo bar bar src/lib.rs",
                CleanupStyle::Code,
                &screen,
                &p
            ),
            "foo foo bar bar src/lib.rs"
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
    fn concise_keeps_uncertainty_about_when() {
        assert_eq!(
            apply_local(
                "um basically you know we should actually deploy kind of now.",
                CleanupStyle::Concise
            ),
            "We should deploy kind of now."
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
    fn a_polish_keeps_what_was_said_and_drops_what_was_not_meant() {
        assert!(!keeps_what_was_said(
            "Please send the signed draft to Pat on Friday.",
            "Please send the draft to Pat on Friday."
        ));
        assert!(!keeps_what_was_said(
            "Pat will check the signed draft before we ship.",
            "Joe will check the signed draft before we ship."
        ));
        // A false start that repeats the opening, a filler and a point made twice.
        let said = "So I think we should, I think we should probably move the review to Friday because, um, the build is not ready. The build is not ready yet, so Friday works better for the review.";
        let clean = "I think we should probably move the review to Friday because the build is not ready yet, so Friday works better.";
        assert!(keeps_what_was_said(said, clean));
        assert!(numbers_kept(said, clean));
        // Losing the reason loses its words: the local text is used instead.
        assert!(!keeps_what_was_said(
            "We should move the review to Friday because the build is not ready and the installer still fails on Windows eleven machines.",
            "We should move the review to Friday."
        ));
        // A negation may be said twice and kept once, never dropped or added.
        assert!(preserves_intent(
            "do not ship it, do not ship it today",
            "Do not ship it today."
        ));
        assert!(!preserves_intent("do not ship it today", "Ship it today."));
        assert!(!preserves_intent("ship it today", "Do not ship it today."));
        // Two negations in two clauses are two things said: both stay.
        assert!(!preserves_intent(
            "don't merge the branch and don't delete the tag",
            "Don't merge the branch and delete the tag."
        ));
        assert!(!preserves_intent(
            "it is not the red one and not the blue one",
            "It is not the red one and the blue one."
        ));
        assert!(preserves_intent(
            "don't merge the branch and don't delete the tag",
            "Don't merge the branch, and don't delete the tag."
        ));
        // A summary is refused however true it is.
        assert!(!preserves_intent(
            "first we check the logs then we restart the service then we watch the dashboard for ten minutes and then we tell the team",
            "Check, restart, watch, tell."
        ));
    }

    #[test]
    fn numbers_stay_unless_the_speaker_took_one_back() {
        assert!(numbers_kept(
            "call at 3, no, 4 on May 12",
            "Call at 4 on May 12."
        ));
        assert!(numbers_kept(
            "it costs 45, it costs 45 a month",
            "It costs 45 a month."
        ));
        assert!(!numbers_kept(
            "it costs 45 a month for 3 seats",
            "It costs 45 a month."
        ));
        assert!(!numbers_kept("it costs 45 a month", "It costs 54 a month."));
        // A word that can correct is no correction without the new number.
        assert!(!numbers_kept(
            "we need 12 more licences, actually that covers the quarter",
            "We need more licences, which covers the quarter."
        ));
        assert!(!numbers_kept(
            "I have 3 kids, no pets",
            "I have kids, no pets."
        ));
        // A number inside a longer one is another number.
        assert!(!numbers_kept(
            "take 1 of the 10, no, 11",
            "Take some of the 11."
        ));
        // A number is the same in words and in digits.
        for (said, kept) in [
            ("take 1 of the 10, no, 11", "Take one of the 11."),
            ("meet at three thirty", "Meet at 3:30."),
            ("we need twenty five chairs", "We need 25 chairs."),
            ("it was twenty twenty six", "It was 2026."),
            ("two hundred and fifty people", "250 people."),
            ("two thousand five hundred seats", "2,500 seats."),
            ("version two point five", "Version 2.5."),
            (
                "first the logs second the tests third the tag",
                "1. The logs\n2. The tests\n3. The tag",
            ),
        ] {
            assert!(numbers_kept(said, kept), "{said}");
        }
        for (said, changed) in [
            ("we need twenty five chairs", "We need 20 chairs."),
            ("meet at three thirty", "Meet at 3:13."),
            ("it takes 1.05 seconds", "It takes 1.5 seconds."),
            ("we need chairs", "We need 4 chairs."),
        ] {
            assert!(!numbers_kept(said, changed), "{said}");
        }
        // Taking back an earlier occurrence does not excuse dropping a later one.
        assert!(!numbers_kept(
            "at 3, no, 4, bring 3 chairs",
            "At 4, bring chairs."
        ));
        assert!(numbers_kept(
            "at 3, no, 4, bring 3 chairs",
            "At 4, bring 3 chairs."
        ));
        // Repeated numbers must keep every un-corrected occurrence, while a
        // taken-back duplicate ("at 3, no, 3") still aligns cleanly.
        assert!(!numbers_kept(
            "bring 3 chairs and 3 tables",
            "Bring 3 chairs and tables."
        ));
        assert!(numbers_kept("at 3, no, 3", "At 3."));
        assert!(!numbers_kept("May 12 then June 3", "June 3, then May 12."));
    }

    #[test]
    fn short_takes_skip_the_model_and_bare_polish_requests_are_known() {
        assert!(!polishable("sounds good, thanks"));
        assert!(polishable("so I think we should move the review to Friday"));
        for said in [
            "Polish this.",
            "polish the text",
            "Please clean this up",
            "Tidy it up",
            "proofread",
        ] {
            assert!(polish_request(said).is_some(), "{said}");
        }
        for said in [
            "make this shorter",
            "polish this into a poem",
            "translate to French",
            "fix the second date",
        ] {
            assert!(polish_request(said).is_none(), "{said}");
        }
    }

    #[test]
    fn a_polished_selection_keeps_its_facts_and_its_place() {
        let said = "  so we we should ship the 12 boxes on Friday unless Kim says no\n";
        assert_eq!(
            polished(
                said,
                "We should ship the 12 boxes on Friday unless Kim says no."
            )
            .as_deref(),
            Some("  We should ship the 12 boxes on Friday unless Kim says no.\n")
        );
        for bad in [
            "We should ship the 20 boxes on Friday unless Kim says no.",
            "We should ship the 12 boxes on Friday.",
            "Sure! Which boxes do you mean?",
            "",
        ] {
            assert_eq!(polished(said, bad), None, "{bad}");
        }
    }

    #[test]
    fn a_counted_list_is_laid_out_where_lists_belong() {
        let p = Preferences::default();
        let said = "We need three things. First, milk. Second, bread. Third, eggs.";
        let write = |style, app| {
            let screen = ScreenContext {
                style: app,
                ..Default::default()
            };
            dictation(said, style, &screen, &p)
        };
        for style in [CleanupStyle::Clean, CleanupStyle::Notes] {
            let list = write(style, AppStyle::default());
            assert!(list.starts_with("We need three things:\n1. "), "{list}");
            assert!(list.contains("\n3. "), "{list}");
        }
        // A new line in a terminal runs a command.
        let line = write(CleanupStyle::Clean, AppStyle::Technical);
        assert!(!line.contains('\n'), "{line}");
        assert_eq!(write(CleanupStyle::Raw, AppStyle::default()), said);
        assert_eq!(
            dictation(
                "come at 5 p.m. and bring the keys",
                CleanupStyle::Clean,
                &ScreenContext::default(),
                &p
            ),
            "Come at 5 p.m. and bring the keys"
        );
    }

    #[test]
    fn a_polished_take_keeps_the_local_opening() {
        assert_eq!(
            keep_opening("we should go now", "We should go now."),
            "we should go now."
        );
        assert_eq!(
            keep_opening("We should go", "We should go."),
            "We should go."
        );
        // The opener went, and the sentence still carries on.
        assert_eq!(
            keep_opening("so we should go", "We should go."),
            "we should go."
        );
        assert_eq!(
            keep_opening("so Pat should go", "Pat should go."),
            "Pat should go."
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
