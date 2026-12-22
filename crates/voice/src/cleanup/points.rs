//! Join a point that was made twice in a row. Only the Thorough strength
//! does this, and only where one sentence says all that the other does.
use super::{
    guard::{sentences, stem},
    speech::key_slice,
};

/// Words that change nothing a sentence says when they are missing from its
/// twin.
fn light(word: &str) -> bool {
    matches!(
        word,
        "" | "the"
            | "a"
            | "an"
            | "is"
            | "are"
            | "was"
            | "were"
            | "be"
            | "been"
            | "will"
            | "has"
            | "have"
            | "that"
            | "this"
            | "so"
            | "and"
            | "just"
            | "really"
            | "yeah"
    )
}

/// Words that make a second sentence a further point: "20 more shirts",
/// "call Pat again", "do not water the plants".
fn adds(word: &str) -> bool {
    word.ends_with("n't")
        || matches!(
            word,
            "more"
                | "another"
                | "other"
                | "again"
                | "also"
                | "too"
                | "extra"
                | "additional"
                | "else"
                | "second"
                | "not"
                | "no"
                | "never"
                | "only"
                | "if"
                | "unless"
                | "until"
                | "without"
                | "except"
                | "might"
                | "may"
                | "maybe"
                | "probably"
        )
}

fn words(sentence: &str) -> Vec<String> {
    let all: Vec<_> = sentence
        .split_whitespace()
        .map(|w| key_slice(w).to_lowercase().replace('’', "'"))
        .collect();
    for lead in [
        &["like", "i", "said"][..],
        &["as", "i", "said"],
        &["again"],
        &["so", "yeah"],
    ] {
        if all.len() > lead.len() + 2 && all.iter().zip(lead).all(|(a, b)| a == b) {
            return all[lead.len()..].to_vec();
        }
    }
    all
}

/// Whether `kept` says everything `gone` does, in the same order, and turns
/// none of it.
fn covers(kept: &[String], gone: &[String]) -> bool {
    let past = |v: &[String]| v.iter().any(|w| matches!(w.as_str(), "was" | "were"));
    if past(kept) != past(gone) || kept.iter().any(|w| adds(w) && !gone.contains(w)) {
        return false;
    }
    let mut left = kept.iter().map(|w| stem(w));
    let mut matched = 0;
    for w in gone.iter().filter(|w| !light(w)) {
        let w = stem(w);
        if !left.any(|k| k == w) {
            return false;
        }
        matched += 1;
    }
    matched >= 3
}

pub(super) fn merge(text: String) -> String {
    let parts = sentences(&text);
    if parts.len() < 2 {
        return text;
    }
    let mut kept: Vec<(&str, Vec<String>)> = Vec::with_capacity(parts.len());
    for part in &parts {
        let said = words(part);
        let told = part.trim_end().ends_with(['?', '!']);
        if let Some((last, before)) = kept
            .last_mut()
            .filter(|(p, _)| !told && !p.trim_end().ends_with(['?', '!']))
        {
            if covers(before, &said) {
                continue;
            }
            if covers(&said, before) {
                (*last, *before) = (part, said);
                continue;
            }
        }
        kept.push((part, said));
    }
    if kept.len() == parts.len() {
        return text;
    }
    let joined: String = kept.iter().map(|(p, _)| *p).collect();
    joined.trim_end().to_owned()
}
