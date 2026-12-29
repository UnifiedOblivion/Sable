//! Punctuation: the marks a speaker says by name, and the ones that end a
//! sentence whose shape is plain.
use super::{
    speech::{dangling, key_slice},
    strip_edge_punct,
};

fn is(word: Option<&&str>, any: &[&str]) -> bool {
    word.is_some_and(|w| {
        any.iter()
            .any(|e| strip_edge_punct(w).eq_ignore_ascii_case(e))
    })
}

/// "Remove the comma", "a question mark", "the trial period": the mark is
/// what the sentence is about.
fn named(before: Option<&&str>) -> bool {
    is(
        before,
        &[
            "a",
            "an",
            "the",
            "this",
            "that",
            "each",
            "every",
            "any",
            "no",
            "another",
            "my",
            "our",
            "your",
            "his",
            "her",
            "its",
            "their",
            "of",
            "one",
            "first",
            "last",
            "trial",
            "grace",
            "time",
            "notice",
            "billing",
            "probation",
            "rest",
            "waiting",
            "oxford",
            "serial",
            "missing",
            "extra",
            "long",
            "short",
            "same",
            "cooling-off",
            "word",
        ],
    )
}

/// Turn marks said by name into marks.
pub(super) fn spoken(raw: &str) -> String {
    let words: Vec<&str> = raw.split_whitespace().collect();
    let mut out = String::with_capacity(raw.len());
    let mut quoted_until = None;
    let mut open = false;
    let mut i = 0;
    while i < words.len() {
        let word = words[i];
        let before = i.checked_sub(1).and_then(|j| words.get(j));
        let next = words.get(i + 1);
        let core = strip_edge_punct(word);
        // Every mark's name starts with one of these letters.
        let candidate = core.as_bytes().first().is_some_and(|b| {
            matches!(
                b.to_ascii_lowercase(),
                b'c' | b'p' | b'q' | b'e' | b'f' | b'n' | b's'
            )
        });
        let (mark, len) = if !candidate || named(before) {
            ("", 1)
        } else if core.eq_ignore_ascii_case("comma") {
            (",", 1)
        } else if core.eq_ignore_ascii_case("semicolon") {
            (";", 1)
        } else if core.eq_ignore_ascii_case("period") && !is(next, &["of", "piece", "drama"]) {
            (".", 1)
        } else if core.eq_ignore_ascii_case("full") && is(next, &["stop"]) {
            (".", 2)
        } else if core.eq_ignore_ascii_case("question") && is(next, &["mark"]) {
            ("?", 2)
        } else if core.eq_ignore_ascii_case("exclamation") && is(next, &["mark", "point"]) {
            ("!", 2)
        } else if core.eq_ignore_ascii_case("new")
            && is(next, &["line"])
            && !is(words.get(i + 2), &["of", "item", "items", "manager"])
        {
            ("\n", 2)
        } else if core.eq_ignore_ascii_case("new") && is(next, &["paragraph"]) {
            ("\n\n", 2)
        } else {
            ("", 1)
        };
        if !mark.is_empty() {
            // "Today, period": the stop replaces the pause before it.
            if matches!(mark, "." | "?" | "!") && out.ends_with(',') {
                out.pop();
            }
            if mark.starts_with('\n') && out.ends_with(',') {
                out.pop();
            }
            out.push_str(mark);
            i += len;
            continue;
        }
        if quoted_until.is_none() && candidate && core.eq_ignore_ascii_case("quote") {
            // Both ends have to be said, with words between them.
            quoted_until = (i + 2..words.len().min(i + 40)).find(|&j| {
                is(words.get(j), &["unquote"])
                    || is(words.get(j), &["end", "close"]) && is(words.get(j + 1), &["quote"])
            });
            if quoted_until.is_some() && !named(before) {
                open = true;
                i += 1;
                continue;
            }
            quoted_until = None;
        }
        if quoted_until == Some(i) {
            let closing = if is(Some(&word), &["unquote"]) {
                word
            } else {
                i += 1;
                words[i]
            };
            while out.ends_with([',', ' ']) {
                out.pop();
            }
            out.push('”');
            out.push_str(&closing[strip_edge_punct(closing).len()..]);
            quoted_until = None;
            i += 1;
            continue;
        }
        if !out.is_empty() && !out.ends_with('\n') {
            out.push(' ');
        }
        if std::mem::take(&mut open) {
            out.push('“');
        }
        out.push_str(word);
        i += 1;
    }
    out
}

fn subject(word: &str) -> bool {
    matches!(
        word.split('\'').next().unwrap_or(""),
        "i" | "you"
            | "we"
            | "they"
            | "she"
            | "he"
            | "it"
            | "this"
            | "that"
            | "there"
            | "anyone"
            | "anybody"
            | "someone"
            | "everyone"
            | "everybody"
            | "nobody"
    )
}

fn finite(word: &str) -> bool {
    matches!(
        word,
        "is" | "are"
            | "was"
            | "were"
            | "has"
            | "have"
            | "had"
            | "will"
            | "can"
            | "can't"
            | "won't"
            | "isn't"
            | "aren't"
            | "wasn't"
            | "doesn't"
            | "didn't"
            | "needs"
            | "should"
    )
}

/// What a sentence is, where its first words settle it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Question,
    Statement,
    Unclear,
}

fn shape(sentence: &str) -> Shape {
    if sentence.contains(['/', '\\', '_', '@', '"', '“', '”']) {
        return Shape::Unclear;
    }
    let mut keys: [&str; 5] = [""; 5];
    let mut lower: [String; 5] = Default::default();
    let mut words = sentence.split_whitespace().peekable();
    // "So can you", "hey, are you": the opener changes nothing.
    while words.peek().is_some_and(|w| {
        [
            "so", "and", "but", "okay", "ok", "hey", "hi", "well", "also", "oh", "then",
        ]
        .iter()
        .any(|o| key_slice(w).eq_ignore_ascii_case(o))
    }) {
        words.next();
    }
    let rest = words.clone();
    for (slot, word) in lower.iter_mut().zip(words) {
        *slot = key_slice(word).to_ascii_lowercase().replace('’', "'");
    }
    for (key, low) in keys.iter_mut().zip(&lower) {
        *key = low;
    }
    let [first, second, third, ..] = keys;
    let later = |any: &[&str], skip: usize| {
        rest.clone()
            .skip(skip)
            .any(|w| any.iter().any(|a| key_slice(w).eq_ignore_ascii_case(a)))
    };
    let thing = matches!(second, "it" | "this" | "that");
    if keys[..4] == ["what", "i", "mean", "is"] {
        return Shape::Statement;
    }
    let asks = match first {
        "can" | "could" | "would" | "will" | "are" | "is" | "am" | "was" | "were" | "does"
        | "has" | "isn't" | "aren't" | "didn't" | "won't" | "can't" | "couldn't" | "wouldn't"
        | "doesn't" | "haven't" | "hasn't" | "wasn't" => subject(second),
        // "Do it now", "did that yesterday" and "have it ready" ask nothing.
        "do" | "did" | "have" | "may" => subject(second) && !thing && second != "there",
        // "Should you need anything, call" is a condition.
        "should" => subject(second) && !sentence.contains(','),
        "what" | "where" | "when" | "why" | "who" | "how" | "which" => {
            let asking = |w: &str| {
                matches!(
                    w,
                    "is" | "are"
                        | "was"
                        | "were"
                        | "do"
                        | "does"
                        | "did"
                        | "can"
                        | "could"
                        | "should"
                        | "would"
                        | "will"
                )
            };
            // "What is clear is that we ship" states.
            if first == "who" && !asking(second) {
                // "Who left the milk out", but not "who knows".
                !third.is_empty()
                    && !subject(second)
                    && !matches!(second, "knows" | "cares" | "dares" | "ever")
            } else if asking(second) {
                !third.is_empty() && !later(&["is", "was", "are"], 2)
            } else {
                // "What time does the train leave", "how long will it take".
                matches!(first, "what" | "which" | "how")
                    && !subject(second)
                    && (2..4).any(|i| {
                        asking(keys[i])
                            && (subject(keys[i + 1])
                                || matches!(keys[i + 1], "the" | "a" | "my" | "your" | "our"))
                    })
                    && !later(&["is", "are", "was"], 5)
            }
        }
        _ => false,
    };
    if asks {
        return Shape::Question;
    }
    let long = !keys[4].is_empty();
    let states = long
        && (subject(first)
            || matches!(first, "please" | "let's")
            || first == "let" && second == "me"
            || first == "maybe" && subject(second)
            || matches!(
                first,
                "the" | "my" | "our" | "your" | "his" | "her" | "their"
            ) && rest
                .clone()
                .skip(2)
                .any(|w| finite(&key_slice(w).to_ascii_lowercase().replace('’', "'")))
                && !later(&["that", "which", "who", "whose"], 1));
    if states {
        Shape::Statement
    } else {
        Shape::Unclear
    }
}

/// Give each question its mark and, where `stops` allows, the last sentence
/// its period. Fragments, identifiers and explicit punctuation stay as the
/// speaker left them.
pub(super) fn finish(text: &mut String, stops: bool) {
    let mut at = 0;
    while at < text.len() {
        let line_end = text[at..].find('\n').map_or(text.len(), |n| at + n);
        let line = &text[at..line_end];
        if super::lists::item(line).is_some() {
            at = line_end + 1;
            continue;
        }
        let mut start = 0;
        let mut fixes: Vec<usize> = Vec::new();
        for (i, _) in line.match_indices(['.', '?', '!']) {
            let next = line[i + 1..].chars().next();
            // The end of a quotation. What follows it starts afresh.
            if let Some(quote) = next.filter(|c| matches!(c, '"' | '”' | '’' | '\'')) {
                start = i + 1 + quote.len_utf8();
                continue;
            }
            if next.is_some_and(|c| !c.is_whitespace())
                || super::abbreviated(line[start..=i].split_whitespace().next_back().unwrap_or(""))
            {
                continue;
            }
            if line.as_bytes()[i] == b'.'
                && !line[..i].ends_with('.')
                && shape(&line[start..i]) == Shape::Question
            {
                fixes.push(at + i);
            }
            start = i + 1;
        }
        let last = line[start..].trim();
        let mark = (last.ends_with(|c: char| c.is_alphanumeric())
            && !last.contains(':')
            && !dangling(
                &key_slice(last.split_whitespace().next_back().unwrap_or("")).to_ascii_lowercase(),
            ))
        .then(|| match shape(last) {
            Shape::Question if last.split_whitespace().count() >= 3 => Some('?'),
            Shape::Statement if stops && line_end == text.len() => Some('.'),
            _ => None,
        })
        .flatten();
        for i in fixes {
            text.replace_range(i..=i, "?");
        }
        let mut end = line_end;
        if let Some(mark) = mark {
            text.insert(line_end, mark);
            end += 1;
        }
        at = end + 1;
    }
}
