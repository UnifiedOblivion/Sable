//! Use the speaker's context when the model changed spacing or added Markdown.
use super::{
    developer_term, normalized, tongue::Lexicon, CleanupStyle, Preferences, ScreenContext,
};
use std::{borrow::Cow, collections::HashMap};

pub(super) fn agent_chat(screen: &ScreenContext) -> bool {
    let app = screen.app.to_ascii_lowercase();
    app.starts_with("t3 code")
        || app.starts_with("t3code")
        || matches!(app.trim_end_matches(".exe"), "claude" | "codex" | "chatgpt")
}
pub(super) fn coding(style: CleanupStyle, screen: &ScreenContext) -> bool {
    style.coding()
        || agent_chat(screen)
        || screen
            .app
            .trim_end_matches(".exe")
            .eq_ignore_ascii_case("cursor")
}

// Markup that was present must survive. Never mistake a single delimiter,
// a fenced code block, or punctuation inside a path for an inline span.
fn spans<'a>(text: &'a str, mark: &'a str) -> impl Iterator<Item = (usize, &'a str)> + 'a {
    let mut left = 0;
    std::iter::from_fn(move || {
        while let Some(at) = text[left..].find(mark) {
            let start = left + at;
            left = start + mark.len();
            let ch = mark.as_bytes()[0];
            if text.as_bytes().get(left) == Some(&ch)
                || start > 0 && text.as_bytes()[start - 1] == ch
            {
                continue;
            }
            let n = text[left..].find(mark)?;
            let inner = &text[left..left + n];
            if inner.is_empty()
                || inner.contains(['\n', '\r'])
                || inner.trim() != inner
                || text.as_bytes().get(left + n + mark.len()) == Some(&ch)
            {
                continue;
            }
            left += n + mark.len();
            return Some((start, inner));
        }
        None
    })
}
fn strip_added<'a>(old: &str, text: &'a str, mark: &str) -> Cow<'a, str> {
    let mut kept = 0;
    let mut out = String::new();
    for (at, inside) in spans(text, mark) {
        let end = at + inside.len() + 2 * mark.len();
        if old.contains(&text[at..end]) {
            continue;
        }
        out.push_str(&text[kept..at]);
        out.push_str(inside);
        kept = end;
    }
    if kept == 0 {
        return Cow::Borrowed(text);
    }
    out.push_str(&text[kept..]);
    Cow::Owned(out)
}
pub(super) fn plain_for_check<'a>(old: &str, text: &'a str) -> Cow<'a, str> {
    strip_added(old, text, "`")
}
pub(crate) fn markup(
    old: &str,
    text: &str,
    style: CleanupStyle,
    screen: &ScreenContext,
    wish: &str,
) -> String {
    let mut out = text.to_owned();
    let asked = wish.to_lowercase();
    let keep_code = style.coding() && screen.permits_lines() && agent_chat(screen);
    for (mark, keep) in [
        ("`", keep_code || asked.contains("backtick")),
        ("**", style == CleanupStyle::Notes || asked.contains("bold")),
    ] {
        if !keep {
            if let Cow::Owned(clean) = strip_added(old, &out, mark) {
                out = clean
            }
        }
        for (at, s) in spans(old, mark) {
            let original = &old[at..at + s.len() + 2 * mark.len()];
            if out.contains(original) || out.matches(s).count() != 1 {
                continue;
            }
            let pos = out.find(s).unwrap();
            let end = pos + s.len();
            if !out[..pos].ends_with(char::is_alphanumeric)
                && !out[end..].starts_with(char::is_alphanumeric)
            {
                out.replace_range(pos..end, original);
            }
        }
    }
    out
}

fn levels(text: &str) -> Vec<(usize, &str)> {
    let low = text.to_ascii_lowercase();
    let word = |c: char| c.is_alphanumeric() || "_./-@".contains(c);
    let mut hits = vec![];
    for (at, _) in low.match_indices("high") {
        let end = at + 4;
        if low[end..].starts_with(|c: char| c.is_alphanumeric() || "_-@/".contains(c)) {
            continue;
        }
        for form in ["extra high", "extra-high", "x high", "x-high", "xhigh"] {
            if low[..end].ends_with(form) && !low[..end - form.len()].ends_with(word) {
                hits.push((end - form.len(), &text[end - form.len()..end]));
                break;
            }
        }
    }
    hits
}

fn levels_as_spoken(
    source: &str,
    out: &mut String,
    coding: bool,
    screen: &ScreenContext,
    prefs: &Preferences,
) {
    if !out.to_ascii_lowercase().contains("high") {
        return;
    }
    let old = levels(source);
    let new = levels(out);
    if old.len() != new.len() {
        return;
    }
    let mut changes = vec![];
    for ((i, said), (j, written)) in old.into_iter().zip(new) {
        let joined = developer_term(&source[..i], &source[i..], coding).is_some()
            || said.eq_ignore_ascii_case("xhigh");
        let explicit = prefs
            .dictionary
            .iter()
            .any(|p| p.spoken.eq_ignore_ascii_case(said))
            || screen
                .terms
                .iter()
                .any(|s| normalized(s) == normalized(said));
        let form = if joined && !explicit { "xhigh" } else { said };
        if written != form {
            changes.push((j..j + written.len(), form))
        }
    }
    for (range, form) in changes.into_iter().rev() {
        out.replace_range(range, form)
    }
}

// Detect two neighbouring source words joined by the model. Leave literal
// identifiers and on-screen terms alone. Never split one number into two.
fn spaces(source: &str, output: &str, screen: &ScreenContext, prefs: &Preferences) -> String {
    let lower = source.to_lowercase();
    let lex = Lexicon::of(source);
    let mut pairs = HashMap::new();
    let mut prev = None;
    for raw in lower.split_whitespace() {
        let w = raw.trim_matches(|c: char| !c.is_alphanumeric());
        if let Some(a) = prev {
            if raw.starts_with(w) && !w.is_empty() {
                let a: &str = a;
                if !matches!(a, "x" | "extra")
                    && !(a.ends_with(char::is_numeric) && w.starts_with(char::is_numeric))
                {
                    pairs.insert(format!("{a}{w}"), a.chars().count());
                    if let Some((value, false)) = lex.number(w) {
                        pairs.insert(format!("{a}{value}"), a.chars().count());
                    }
                }
            }
        }
        prev = (!w.is_empty() && raw.ends_with(w) && w.chars().all(char::is_alphanumeric))
            .then_some(w);
    }
    let mut out = String::with_capacity(output.len());
    for raw in output.split_inclusive(char::is_whitespace) {
        let word = raw.trim_matches(|c: char| c.is_whitespace() || ",.;:!?()'\"".contains(c));
        let key = word.to_lowercase();
        if let Some(&n) = pairs.get(&key) {
            if !lower.contains(&key)
                && !word.chars().skip(1).any(char::is_uppercase)
                && !screen.terms.iter().any(|s| normalized(s) == key)
                && !prefs
                    .dictionary
                    .iter()
                    .chain(&prefs.built_in_words)
                    .any(|p| normalized(&p.written) == key)
            {
                if let Some((index, _)) = word.char_indices().nth(n) {
                    let i = raw.find(word).unwrap() + index;
                    out.push_str(&raw[..i]);
                    out.push(' ');
                    out.push_str(&raw[i..]);
                    continue;
                }
            }
        }
        out.push_str(raw)
    }
    out
}
pub(crate) fn draft(
    source: &str,
    answer: &str,
    style: CleanupStyle,
    screen: &ScreenContext,
    prefs: &Preferences,
) -> String {
    let mut text = markup(source, answer, style, screen, prefs.instructions(style));
    levels_as_spoken(source, &mut text, coding(style, screen), screen, prefs);
    spaces(source, &text, screen, prefs)
}
