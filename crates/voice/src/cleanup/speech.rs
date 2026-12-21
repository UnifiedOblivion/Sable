//! Repair a single speaker's hesitations before layout. Work one line at
//! a time, on original spellings. Comparisons never replace the user's text.
use super::{is_filler, strip_edge_punct};
use std::borrow::Cow;

type KeySpan = (u32, u32);

fn key_slice(word: &str) -> &str {
    strip_edge_punct(word.trim_end_matches(['…', '—', '–']))
}

fn push_key(buf: &mut String, word: &str) -> KeySpan {
    let start = buf.len() as u32;
    let slice = key_slice(word);
    if slice.is_ascii() {
        for &b in slice.as_bytes() {
            buf.push(b.to_ascii_lowercase() as char);
        }
    } else {
        for ch in slice.chars() {
            buf.push(ch.to_ascii_lowercase());
        }
    }
    (start, buf.len() as u32)
}

#[inline]
fn key_at(buf: &str, span: KeySpan) -> &str {
    &buf[span.0 as usize..span.1 as usize]
}

fn eq_key(word: &str, expected: &str) -> bool {
    key_slice(word).eq_ignore_ascii_case(expected)
}

fn is_integer_word(word: &str) -> bool {
    integer(key_slice(word))
}

fn dangling(word: &str) -> bool {
    matches!(
        word,
        "the"
            | "and"
            | "or"
            | "with"
            | "to"
            | "of"
            | "for"
            | "from"
            | "because"
            | "into"
            | "a"
            | "an"
            | "our"
            | "my"
            | "your"
            | "their"
            | "without"
            | "unless"
            | "until"
            | "if"
            | "whether"
            | "including"
            | "between"
    )
}

// Only a known continuation loses a recognizer-inserted capital. A short
// proper name, a project name or an identifier may be next after "to."
fn continuation(word: &str) -> bool {
    dangling(word)
        || matches!(
            word,
            "we" | "they"
                | "you"
                | "she"
                | "he"
                | "it"
                | "that"
                | "this"
                | "these"
                | "those"
                | "there"
                | "then"
                | "is"
                | "are"
                | "be"
                | "have"
                | "not"
                | "just"
                | "still"
                | "also"
                | "really"
                | "probably"
                | "actually"
                | "move"
                | "add"
                | "make"
                | "take"
                | "get"
                | "go"
                | "keep"
                | "change"
                | "remove"
                | "review"
                | "send"
                | "give"
                | "do"
                | "use"
                | "see"
                | "build"
                | "finish"
                | "check"
                | "fix"
                | "update"
                | "include"
                | "try"
                | "start"
                | "work"
                | "run"
                | "look"
                | "call"
                | "create"
                | "show"
                | "put"
                | "write"
                | "avoid"
                | "leave"
                | "open"
                | "close"
                | "find"
                | "say"
                | "ask"
                | "think"
                | "set"
                | "stop"
                | "meet"
                | "new"
                | "same"
                | "other"
                | "figure"
                | "talk"
                | "bring"
                | "push"
                | "delay"
                | "share"
                | "pick"
                | "schedule"
                | "adjust"
                | "please"
        )
}

fn splice(words: &mut [Cow<'_, str>], keys: &[KeySpan], buf: &str) {
    for i in 1..words.len() {
        let prev = words[i - 1].as_ref();
        let last = key_at(buf, keys[i - 1]);
        let next = key_at(buf, keys[i]);
        if !(prev.ends_with('.') || prev.ends_with('…'))
            || next.is_empty()
            || prev.chars().all(|c| !c.is_ascii_lowercase())
            || prev.trim_end_matches('.').contains('.')
        {
            continue;
        }
        let before = i.checked_sub(2).map(|j| key_at(buf, keys[j])).unwrap_or("");
        let subject = matches!(
            next,
            "i" | "we" | "she" | "he" | "you" | "they" | "it" | "there" | "this" | "that"
        );
        // "I had to. They insisted." and "I can. We should go." are complete.
        let dependent = dangling(last)
            && !(last == "to"
                && subject
                && matches!(
                    before,
                    "had"
                        | "have"
                        | "need"
                        | "want"
                        | "used"
                        | "supposed"
                        | "able"
                        | "going"
                        | "her"
                        | "him"
                        | "them"
                        | "me"
                        | "us"
                        | "you"
                        | "asked"
                        | "told"
                ));
        let modal = matches!(
            last,
            "should"
                | "would"
                | "could"
                | "must"
                | "will"
                | "can"
                | "might"
                | "please"
                | "let's"
                | "let’s"
        ) && !subject
            && continuation(next);
        if !dependent && !modal {
            continue;
        }
        let len = prev.trim_end_matches(['.', '…']).len();
        match &mut words[i - 1] {
            Cow::Borrowed(s) => *s = &s[..len],
            Cow::Owned(s) => s.truncate(len),
        }
        if continuation(next)
            && words[i].starts_with(|c: char| c.is_ascii_uppercase())
            && !words[i].chars().skip(1).any(char::is_uppercase)
        {
            words[i].to_mut()[..1].make_ascii_lowercase();
        }
    }
}

fn opening(p: &[KeySpan], buf: &str) -> bool {
    let Some((&who, rest)) = p.split_first() else {
        return false;
    };
    if !matches!(key_at(buf, who), "i" | "we") {
        return false;
    }
    match rest.len() {
        2 => matches!(
            (key_at(buf, rest[0]), key_at(buf, rest[1])),
            ("want" | "wanted", "to")
        ),
        3 => matches!(
            (
                key_at(buf, rest[0]),
                key_at(buf, rest[1]),
                key_at(buf, rest[2])
            ),
            ("would", "like", "to") | ("was" | "were", "going", "to")
        ),
        _ => false,
    }
}

fn spans_equal(a: &[KeySpan], b: &[KeySpan], buf: &str) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(&x, &y)| key_at(buf, x) == key_at(buf, y))
}

fn line(raw: &str, smooth: bool) -> String {
    let tokens: Vec<_> = raw.split_whitespace().collect();
    if tokens.is_empty() {
        return String::new();
    }
    let mut key_buf = String::with_capacity(raw.len());
    let mut words: Vec<Cow<'_, str>> = Vec::with_capacity(tokens.len());
    let mut keys: Vec<KeySpan> = Vec::with_capacity(tokens.len());
    let mut i = 0;
    while i < tokens.len() {
        let word = tokens[i];
        if is_filler(word.trim_end_matches(['…', '—', '–'])) {
            if smooth
                && tokens.get(i + 1).is_some()
                && keys.last().is_some_and(|&w| dangling(key_at(&key_buf, w)))
            {
                remove_comma(&mut words);
            }
            i += 1;
            continue;
        }
        let k = push_key(&mut key_buf, word);
        let ks = key_at(&key_buf, k);
        let boundary = words
            .last()
            .is_none_or(|w| w.ends_with([',', '.', '…', '—', '–']));
        // Require an aside. "Do you know", "I mean it" and "like the
        // previous version" are not filler.
        if boundary
            && i + 2 < tokens.len()
            && tokens[i + 1].ends_with(',')
            && ((ks == "you" && eq_key(tokens[i + 1], "know"))
                || (ks == "i" && eq_key(tokens[i + 1], "mean")))
        {
            remove_comma(&mut words);
            i += 2;
            continue;
        }
        if boundary && ks == "like" && word.ends_with(',') && i + 1 < tokens.len() {
            remove_comma(&mut words);
            i += 1;
            continue;
        }
        // Treat only adjacent, explicitly withdrawn numeric values as a
        // correction. "3 kids, no pets" and "3, no more than 4" stay intact.
        if matches!(ks, "no" | "sorry" | "correction")
            && word.ends_with(',')
            && words.last().is_some_and(|w| w.ends_with(','))
            && keys.last().is_some_and(|&s| integer(key_at(&key_buf, s)))
            && tokens.get(i + 1).is_some_and(|&s| is_integer_word(s))
        {
            words.pop();
            keys.pop();
            i += 1;
            continue;
        }
        words.push(Cow::Borrowed(word));
        keys.push(k);
        i += 1;
    }

    // Work backwards from each possible join. Only discard an exact first
    // copy. Keep the final copy's punctuation and any newly supplied detail.
    let mut out: Vec<Cow<'_, str>> = Vec::with_capacity(words.len());
    let mut norm: Vec<KeySpan> = Vec::with_capacity(words.len());
    for i in 0..words.len() {
        let stop = out
            .last()
            .is_some_and(|s| matches!(s.as_ref(), "—" | "–" | "-" | "..." | "…"));
        let end = out.len() - usize::from(stop);
        let last = end.checked_sub(1).map(|j| out[j].as_ref()).unwrap_or("");
        let pause = stop || last.ends_with([',', '.', '…', '—', '–']);
        let ki = key_at(&key_buf, keys[i]);
        // An abandoned opening with no object can be restated in a different
        // tense. Require the same speaker and a correction or cut-off.
        // Never carry this across a name, negation or condition.
        let correction = matches!(ki, "actually" | "sorry" | "rather") && words[i].ends_with(',');
        let start = i + usize::from(correction);
        let restart = pause
            && (correction || stop || last.ends_with(['…', '—', '–']))
            && [3, 4]
                .iter()
                .any(|&n| start + n < keys.len() && opening(&keys[start..start + n], &key_buf));
        if let Some(cut) = [3, 4]
            .into_iter()
            .filter_map(|n| end.checked_sub(n))
            .find(|&a| {
                restart
                    && keys
                        .get(start)
                        .zip(norm.get(a))
                        .is_some_and(|(&x, &y)| key_at(&key_buf, x) == key_at(&key_buf, y))
                    && opening(&norm[a..end], &key_buf)
            })
        {
            out.truncate(cut);
            norm.truncate(cut);
            if correction {
                continue;
            }
            out.push(std::mem::replace(&mut words[i], Cow::Borrowed("")));
            norm.push(keys[i]);
            continue;
        }
        if end != 0
            && key_at(&key_buf, norm[end - 1]) == ki
            && i + 1 < keys.len()
            && (stop || last.ends_with([',', '…', '—', '–']))
            && matches!(
                ki,
                "i" | "we"
                    | "they"
                    | "it"
                    | "you"
                    | "he"
                    | "she"
                    | "the"
                    | "a"
                    | "an"
                    | "our"
                    | "to"
                    | "and"
                    | "please"
            )
        {
            out.truncate(end - 1);
            norm.truncate(end - 1);
            out.push(std::mem::replace(&mut words[i], Cow::Borrowed("")));
            norm.push(keys[i]);
            continue;
        }
        let limit = end.min(keys.len() - i).min(24);
        if !last.ends_with(['?', '!', ':', ';']) {
            for n in (2..=limit).rev() {
                let phrase = &keys[i..i + n];
                if !spans_equal(&norm[end - n..end], phrase, &key_buf)
                    || phrase.iter().any(|&w| key_at(&key_buf, w).is_empty())
                    || (phrase
                        .iter()
                        .any(|&w| key_at(&key_buf, w).contains(char::is_numeric))
                        && keys.get(i + n).is_some_and(|&w| {
                            matches!(
                                key_at(&key_buf, w),
                                "more" | "extra" | "additional" | "each"
                            )
                        }))
                    || !phrase
                        .iter()
                        .any(|&w| key_at(&key_buf, w).chars().any(char::is_alphabetic))
                    || out[end - n..end - 1]
                        .iter()
                        .any(|s| s.ends_with(['.', '?', '!', ':', ';']))
                {
                    continue;
                }
                // Without a break, a short repeated refrain is ambiguous.
                let starter = matches!(
                    key_at(&key_buf, phrase[0]),
                    "i" | "we"
                        | "it"
                        | "they"
                        | "he"
                        | "she"
                        | "you"
                        | "please"
                        | "can"
                        | "could"
                        | "would"
                        | "should"
                        | "let's"
                        | "let’s"
                        | "the"
                        | "to"
                        | "and"
                        | "that"
                        | "if"
                        | "for"
                );
                let unfinished = dangling(key_at(&key_buf, phrase[n - 1])) && i + n < keys.len();
                if !starter && !unfinished && ((!pause && n < 4) || (n == 2 && i + n == keys.len()))
                {
                    continue;
                }
                let first = std::mem::replace(&mut out[end - n], Cow::Borrowed(""));
                out.truncate(end - n);
                norm.truncate(end - n);
                // Preserve the casing at the insertion point after a false stop.
                if first.chars().all(char::is_lowercase)
                    && starter
                    && !words[i].chars().skip(1).any(char::is_uppercase)
                {
                    words[i] = first;
                }
                break;
            }
        }
        out.push(std::mem::replace(&mut words[i], Cow::Borrowed("")));
        norm.push(keys[i]);
    }
    if smooth {
        splice(&mut out, &norm, &key_buf);
    }
    let mut joined = String::with_capacity(raw.len());
    for (idx, word) in out.iter().enumerate() {
        if idx > 0 {
            joined.push(' ');
        }
        joined.push_str(word);
    }
    joined
}

fn integer(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
}

fn remove_comma(words: &mut [Cow<'_, str>]) {
    if let Some(w) = words.last_mut().filter(|w| w.ends_with(',')) {
        match w {
            Cow::Borrowed(s) => *s = &s[..s.len() - 1],
            Cow::Owned(s) => {
                s.pop();
            }
        }
    }
}

pub(super) fn repair(raw: &str, smooth: bool) -> String {
    if !raw.contains('\n') {
        return line(raw, smooth);
    }
    let mut out = String::with_capacity(raw.len());
    for (idx, part) in raw.split('\n').enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        out.push_str(&line(part, smooth));
    }
    out
}

/// Finish only a recognizably resumed sentence in a completed take.
/// Leave fragments, identifiers and explicit punctuation as the speaker left them.
pub(super) fn finish(text: &mut String) {
    let sentence = text
        .rsplit(['.', '?', '!', '\n'])
        .next()
        .unwrap_or_default()
        .trim();
    if !sentence.ends_with(char::is_alphanumeric) || sentence.contains(['/', '\\', '_', '@', ':']) {
        return;
    }
    let mut words = sentence.split_whitespace();
    let first = key_slice(words.next().unwrap_or_default()).to_ascii_lowercase();
    let second = key_slice(words.next().unwrap_or_default()).to_ascii_lowercase();
    if words.clone().take(3).count() < 3
        || dangling(&key_slice(words.next_back().unwrap_or_default()).to_ascii_lowercase())
    {
        return;
    }
    let subject = |s: &str| {
        matches!(
            s,
            "i" | "you" | "we" | "they" | "she" | "he" | "it" | "this" | "that"
        )
    };
    if matches!(
        first.as_str(),
        "can"
            | "could"
            | "should"
            | "would"
            | "will"
            | "are"
            | "is"
            | "did"
            | "do"
            | "does"
            | "have"
            | "has"
    ) && subject(&second)
    {
        text.push('?');
    } else if subject(&first) || matches!(first.as_str(), "please" | "let's" | "let’s") {
        text.push('.');
    }
}
