//! Review the writing, including the punctuation that a word aligner
//! cannot see. Only a checked rewrite may replace part of the local text.
use super::{changes, facts, guard, lists, marks, tongue::Lexicon, CleanupStrength, ScreenContext};

fn literal(word: &str) -> bool {
    word.starts_with("--")
        || word.len() == 2 && word.starts_with('-') && word.ends_with(char::is_alphabetic)
        || word.contains(['_', '/', '\\', '@', '=', '#', '+'])
        || word.contains("::")
        || word.contains('.') && word.contains(char::is_alphabetic)
        || word.starts_with(char::is_lowercase) && word.chars().any(char::is_uppercase)
}

fn protected(old: &str, new: &str) -> Result<(), &'static str> {
    if old.starts_with("git commit -m \"") && old.ends_with('"') && old != new {
        return Err("Keep the exact command and quoted argument");
    }
    let words = |c: char| ",;:!?()\"'[]*".contains(c);
    for word in old.split_whitespace() {
        let word = word.trim_end_matches('.').trim_matches(words);
        if literal(word)
            && !new
                .split_whitespace()
                .any(|w| w.trim_end_matches('.').trim_matches(words) == word)
        {
            return Err("Copy paths, links, symbols, flags and identifiers exactly");
        }
    }
    // Keep the complete contents of inline spans and fenced blocks, down
    // to indentation. Three backticks must be read before one.
    let mut rest = old;
    while let Some(start) = rest.find('`') {
        let span = &rest[start..];
        let mark = if span.starts_with("```") { "```" } else { "`" };
        let Some(end) = span[mark.len()..].find(mark) else {
            break;
        };
        let n = end + 2 * mark.len();
        if !new.contains(&span[..n]) {
            return Err("Keep the exact code including its backticks and indentation");
        }
        rest = &span[n..];
    }
    for mark in ["**", "](", "~~", "__"] {
        if old.matches(mark).count() > new.matches(mark).count() {
            return Err("Keep Markdown emphasis and link markup");
        }
    }
    for line in old.lines() {
        let s = line.trim_start();
        if (["let ", "const ", "fn ", "def ", "function ", "class "]
            .iter()
            .any(|w| s.starts_with(w))
            && s.contains(['=', '(', '{', ';', ':'])
            || s.ends_with(");")
            || s == "}")
            && !new.lines().any(|l| l == line)
        {
            return Err("Keep code lines unchanged, including indentation");
        }
        if let Some((level, _)) = s
            .split_once(' ')
            .filter(|(w, _)| !w.is_empty() && w.chars().all(|c| c == '#'))
        {
            if !new.lines().any(|l| l.starts_with(&format!("{level} "))) {
                return Err("Keep Markdown heading levels");
            }
        }
    }
    Ok(())
}

fn marked(line: &str) -> bool {
    let line = line.trim_start();
    lists::item(line).is_some() || line.starts_with("- ") || line.starts_with("* ")
}

fn request(text: &str) -> &str {
    for lead in [
        "Okay, so I want you to ",
        "So I want you to ",
        "So what I want you to do is ",
        "I just wanted to ask you to ",
        "I would like you to ",
        "I'd like you to ",
        "I want you to ",
        "I need you to ",
        "What I want you to do is ",
    ] {
        if text
            .get(..lead.len())
            .is_some_and(|p| p.eq_ignore_ascii_case(lead))
        {
            return &text[lead.len()..];
        }
    }
    text
}

/// Locally shorten clear requests, without attempting to paraphrase a
/// fragment or turning a question into an imperative.
pub(super) fn direct(s: &str) -> String {
    let mut out = String::new();
    for sentence in guard::sentences(s) {
        let body = request(sentence);
        let body = if body == sentence {
            [
                "There's a couple of things I noticed, ",
                "There are a couple of things I noticed, ",
            ]
            .iter()
            .find_map(|prefix| sentence.strip_prefix(prefix))
            .map_or(body, request)
        } else {
            body
        };
        if body != sentence && lists::action(body) && !body.trim_end().ends_with('?') {
            out.push_str(&lists::capital(body));
        } else {
            out.push_str(sentence);
        }
    }
    out
}

fn prose(s: &str) -> String {
    // Compare the substance of polite requests. Strip only stock openings,
    // never a condition or hedge, then count exact restatements once.
    let mut seen = std::collections::HashSet::new();
    let mut kept = Vec::new();
    for sentence in guard::sentences(s) {
        let text = request(sentence.trim());
        let text = text.strip_prefix("Please ").unwrap_or(text);
        if seen.insert(text) {
            kept.push(text);
        }
    }
    kept.join("\n")
}

fn compare(
    old: &str,
    new: &str,
    lexicon: &Lexicon,
    strength: CleanupStrength,
    rewrite: bool,
    confidence: bool,
) -> Result<bool, &'static str> {
    let unmarked = super::spelling::plain_for_check(old, new);
    let new = unmarked.as_ref();
    protected(old, new)?;
    if new
        .split_whitespace()
        .any(|t| t.contains("://") && !old.contains(t.trim_end_matches(['.', ','])))
    {
        return Err("Keep links unchanged");
    }
    // "Send the draft. I think..." does not specify the recipient.
    // An "I" somewhere else in the take does not license "Send me".
    for person in ["me", "him", "her", "us", "them"] {
        let contains = |s: &str| {
            s.split_whitespace()
                .any(|w| super::strip_edge_punct(w).eq_ignore_ascii_case(person))
        };
        if contains(new)
            && !contains(old)
            && new
                .to_lowercase()
                .split_whitespace()
                .collect::<Vec<_>>()
                .windows(2)
                .any(|w| {
                    matches!(
                        w[0],
                        "to" | "tell"
                            | "send"
                            | "ask"
                            | "give"
                            | "show"
                            | "email"
                            | "notify"
                            | "call"
                    ) && super::strip_edge_punct(w[1]) == person
                })
        {
            return Err("Do not add a recipient");
        }
    }
    let aligned = guard::check(old, new, strength, lexicon).is_ok()
        || rewrite && {
            let (a, b) = (prose(old), prose(new));
            (a != old || b != new)
                && guard::check(&a, &b, CleanupStrength::Thorough, lexicon).is_ok()
        };
    facts::inspect(old, new, lexicon, aligned, confidence)
}

/// Record precisely what the reviewer saw. A new difference in the
/// replacement has not been reviewed and cannot be silently accepted.
pub(crate) fn concern(old: &str, new: &str, reason: &str) -> changes::Changes {
    let lex = Lexicon::of(old);
    let mut diff = changes::compare(&facts::plain(old), &facts::plain(new), &lex);
    let word = |c: char| ",.;:!?\"'[]*`".contains(c);
    let present = |s: &str| {
        new.split_whitespace()
            .any(|w| w.trim_matches(word).eq_ignore_ascii_case(s))
    };
    let mut specific = String::new();
    for sentence in guard::sentences(old) {
        for token in sentence.split_whitespace() {
            let item = token.trim_matches(word);
            let key = item.to_lowercase();
            let info = lex.word(&key);
            let relevant = if reason.contains("number") || reason.contains("currency") {
                item.contains(char::is_numeric) || lex.number(&key).is_some()
            } else if reason.contains("date") && !reason.contains("names") {
                changes::date(&key).is_some()
            } else if reason.contains("condition") {
                matches!(
                    info.kind,
                    Some(
                        "if" | "before"
                            | "after"
                            | "unless"
                            | "until"
                            | "except"
                            | "without"
                            | "only"
                    )
                )
            } else if reason.contains("negation") {
                matches!(info.kind, Some("not" | "never")) || key.ends_with("n't")
            } else if reason.contains("flags")
                || reason.contains("code")
                || reason.contains("command")
            {
                literal(item)
            } else {
                item.starts_with(char::is_uppercase) && info.content()
            };
            if relevant && !present(item) {
                specific.push_str(&format!(" Missing {item:?} from {:?}.", sentence.trim()));
            }
        }
    }
    if specific.is_empty() && diff.message.is_empty() {
        // A swap can have identical vocabulary on both sides.
        for sentence in guard::sentences(old) {
            if !new.contains(sentence.trim()) {
                specific.push_str(&format!(" Check the relations in {:?}.", sentence.trim()));
            }
        }
    }
    diff.message = format!("{reason}.{specific}{}", diff.message);
    diff
}

pub(crate) fn without_commentary<'a>(source: &str, answer: &'a str) -> &'a str {
    let mut text = answer;
    for opening in [
        "Sure! Here is the text:",
        "Here is the text:",
        "Sure! Here's the text:",
        "Here is the corrected text:",
    ] {
        if !source.starts_with(opening) {
            if let Some(rest) = text.strip_prefix(opening) {
                text = rest.trim_start();
            }
        }
    }
    if !source.contains("Note:") {
        if let Some((body, _)) = text.rsplit_once("\nNote:") {
            text = body.trim_end();
        }
    }
    text
}

/// An accepted answer, a checked mixture, or the original local text.
pub(crate) fn reviewed(
    local: &str,
    answer: &str,
    screen: &ScreenContext,
    strength: CleanupStrength,
    rewrite: bool,
    lists: bool,
    instructions: &str,
) -> (String, &'static str, &'static str) {
    let custom = !instructions.is_empty();
    let answer = guard::unwrapped(local, without_commentary(local, answer));
    let lists = lists && screen.permits_lines() && !screen.continues();
    let mut original = local.to_owned();
    marks::finish(&mut original, false);
    let canonical = |text: &str| super::rewrite(text, &screen.terms, None, true);
    let check = |a: &str, b: &str, lex: &Lexicon| {
        if !lists && b.lines().any(marked) && !a.lines().any(marked) {
            return Err("Lists disabled for this field");
        }
        if !screen.permits_lines() && b.contains(['\r', '\n']) {
            return Err("Single-line destination");
        }
        if custom {
            let from = lex.tongue.code;
            let to = Lexicon::of(b).tongue.code;
            // A short sample may score below the language threshold.
            // Use that weaker signal only for an explicit language request.
            if from != to
                && (!from.is_empty() && !to.is_empty()
                    || translation_request(&instructions.to_lowercase()))
            {
                protected(a, &super::spelling::plain_for_check(a, b))?;
                return facts::requested(a, b, "", true);
            }
        }
        compare(&canonical(a), &canonical(b), lex, strength, rewrite, false)
    };
    let result = check(&original, answer, &Lexicon::of(&original));
    let Err(reason) = result else {
        return (
            answer.to_owned(),
            "used",
            if result == Ok(true) || custom {
                ""
            } else {
                "Check the facts"
            },
        );
    };
    if !rewrite && !original.lines().any(marked) && !answer.lines().any(marked) {
        if let Some(part) =
            guard::patch_with(&original, answer, |a, b, lex| check(a, b, lex) == Ok(true))
        {
            if part != original {
                return (part, "partial", reason);
            }
        }
    }
    (local.into(), "refused", reason)
}

fn translation_request(wish: &str) -> bool {
    wish.split(|c: char| !c.is_alphabetic()).any(|w| {
        matches!(
            w,
            "translate"
                | "übersetze"
                | "übersetzen"
                | "traducir"
                | "tradúcelo"
                | "traduce"
                | "traduzca"
        )
    }) || [
        "in english",
        "in german",
        "in spanish",
        "auf englisch",
        "ins englische",
        "ins deutsche",
        "ins spanische",
        "auf deutsch",
        "en inglés",
        "en español",
    ]
    .iter()
    .any(|p| wish.contains(p))
}

/// A rewrite preserves the selection's facts. A request to change content
/// (for example "replace May with June") is a different kind of edit.
pub(crate) fn check_edit(wish: &str, old: &str, new: &str) -> Result<bool, &'static str> {
    let wish = wish.to_lowercase();
    let old = if [
        "drop the greeting",
        "remove the greeting",
        "without the greeting",
        "remove the salutation",
    ]
    .iter()
    .any(|w| wish.contains(w))
    {
        old.split_once([',', '!', '\n'])
            .filter(|(g, _)| {
                g.split_whitespace().count() <= 4
                    && g.split_whitespace().next().is_some_and(|w| {
                        matches!(
                            w.to_lowercase().as_str(),
                            "hi" | "hey" | "hello" | "dear" | "hallo" | "hola"
                        )
                    })
            })
            .map_or(old, |(_, body)| body.trim_start())
    } else {
        old
    };
    let has = |words: &[&str]| {
        wish.split(|c: char| !c.is_alphabetic())
            .any(|w| words.contains(&w))
    };
    if has(&["bullet", "bullets", "bulleted"])
        && ![
            "remove the bullets",
            "without bullets",
            "no bullets",
            "avoid bullets",
            "remove bullets",
            "unbullet",
        ]
        .iter()
        .any(|p| wish.contains(p))
        && !new.lines().any(marked)
    {
        return Err("Put each item on its own bullet line");
    }
    let (old, new) = (old.trim(), new.trim());
    // A literal substitution licenses that substitution alone, even in a
    // compound wish. Apply it to the reference, never to the model answer.
    let preserve = has(&["without", "never", "not", "don", "avoid"]);
    for (verb, separator) in [
        ("replace ", " with "),
        ("change ", " to "),
        ("rename ", " to "),
        ("ersetze ", " durch "),
        ("reemplaza ", " por "),
    ] {
        if preserve {
            break;
        }
        if let Some((from, to)) = wish
            .split_once(verb)
            .and_then(|(_, s)| s.split_once(separator))
        {
            let from = from.trim_matches([' ', '"', '\'']);
            let to = to
                .split([',', '.', ';'])
                .next()
                .unwrap_or("")
                .split(" and ")
                .next()
                .unwrap_or("")
                .trim_matches([' ', '"', '\'']);
            if !from.is_empty() && !to.is_empty() && old.to_lowercase().contains(from) {
                // Preserve the rest of the reference, including case-sensitive
                // paths and names such as May, when changing a single value.
                let mut expected = String::new();
                let mut rest = old;
                while !rest.is_empty() {
                    if rest
                        .get(..from.len())
                        .is_some_and(|s| s.to_lowercase() == from)
                    {
                        expected.push_str(to);
                        rest = &rest[from.len()..];
                    } else {
                        let c = rest.chars().next().unwrap();
                        expected.push(c);
                        rest = &rest[c.len_utf8()..];
                    }
                }
                if !new.to_lowercase().contains(to) {
                    return Err("Make the requested substitution");
                }
                return compare(
                    &expected,
                    new,
                    &Lexicon::of(old),
                    CleanupStrength::Thorough,
                    true,
                    false,
                );
            }
        }
    }
    // Transformations that can intentionally change the substance cannot
    // be judged as copy edits. Keep the protections that still apply.
    let translation = translation_request(&wish);
    let changes = translation
        || has(&[
            "translate",
            "redact",
            "summarize",
            "summarise",
            "append",
            "insert",
            "delete",
            "replace",
            "rename",
            "expand",
            "continue",
        ])
        || [
            "change the date",
            "change the deadline",
            "change the time",
            "fix the date",
            "change the name",
            "change the number",
            "add a ",
            "write a ",
            "convert the units",
        ]
        .iter()
        .any(|s| wish.contains(s))
        || wish.contains("remove the ")
            && !has(&["keep", "retain", "preserve", "never", "not", "don"])
            && !has(&[
                "repetition",
                "filler",
                "repeats",
                "redundancy",
                "redundancies",
                "stutters",
                "fluff",
            ]);
    if !preserve
        && (changes
            || has(&[
                "instead",
                "move",
                "say",
                "answer",
                "gist",
                "typos",
                "spelling",
                "rechtschreibung",
                "cut",
            ])
            || wish.contains("take out")
            || wish.contains("add my name"))
    {
        if !has(&["link", "links", "url", "replace", "rename", "redact"]) {
            protected(old, new)?;
        }
        return facts::requested(old, new, &wish, translation);
    }
    let confidence = (has(&[
        "confident",
        "confidently",
        "confidence",
        "direct",
        "firm",
        "firmer",
        "assertive",
        "selbstbewusster",
    ]) || wish.contains("less unsure")
        || wish.contains("remove the hedging"))
        && ![
            "less confident",
            "less direct",
            "less firm",
            "not confident",
            "don't change",
            "keep the uncertainty",
            "keep the hedges",
        ]
        .iter()
        .any(|s| wish.contains(s));
    compare(
        old,
        new,
        &Lexicon::of(old),
        CleanupStrength::Thorough,
        true,
        confidence,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use platform_win::preferences::{CleanupStyle, Preferences};

    #[test]
    fn moving_a_fact_is_different_from_reassigning_it() {
        let wish = "Make this clearer";
        assert!(check_edit(
            wish,
            "A ticket is 34 per person.",
            "A ticket is $34 per person."
        )
        .is_err());
        assert!(check_edit(wish, "Tickets are 80 euros each.", "Tickets are €80 each.").is_ok());
        assert!(check_edit(
            wish,
            "You can take a seat if nobody arrives.",
            "You cannot take a seat if nobody arrives."
        )
        .is_err());
        for (old, good, bad) in [
            (
                "Keep 40 blue cards. Keep 12 green cards.",
                "Keep 12 green cards and 40 blue cards.",
                "Keep 12 blue cards and 40 green cards.",
            ),
            (
                "Send the receipt if Kim agrees.",
                "If Kim agrees, send the receipt.",
                "Unless Kim agrees, send the receipt.",
            ),
            (
                "For the new handbook we need help. Please send the photos by Monday.",
                "Please send the photos for the new handbook by Monday.",
                "Please send the photos by Monday.",
            ),
            (
                "Bring a map. Leave the lamp. We cannot promise a refund.",
                "Bring a map and leave the lamp. We cannot promise a refund.",
                "Bring a map and leave the lamp. We promise a refund.",
            ),
            (
                "When is the train and which platform should I use?",
                "When is the train? Which platform should I use?",
                "The train leaves now. Use the first platform.",
            ),
        ] {
            assert!(
                check_edit(wish, old, good).is_ok(),
                "{old} -> {good}: {:?}",
                check_edit(wish, old, good)
            );
            assert!(check_edit(wish, old, bad).is_err(), "{old} -> {bad}");
        }
        assert!(check_edit(
            wish,
            "git commit -m \"update the tests\"",
            "git commit -m update the tests"
        )
        .is_err());
    }

    #[test]
    fn edits_keep_markup_code_and_untouched_facts() {
        for (old, bad) in [
            ("Open **Help**.", "Open Help."),
            (
                "See [help](https://example.org/a).",
                "See [help](https://example.org/b).",
            ),
            ("Use `cargo test`.", "Use cargo test."),
            ("let start = end + 1;", "let start = end - 1;"),
            (
                "Send the package. I think it is ready.",
                "Send me the package. I think it is ready.",
            ),
        ] {
            assert!(
                check_edit("Make it read better", old, bad).is_err(),
                "{bad}"
            );
        }
        let wish = "Replace 15 with 18 and make it more concise";
        let old = "Send 15 boxes to Una on May 4.";
        assert!(check_edit(wish, old, "Send 18 boxes to Una on May 4.").is_ok());
        assert!(check_edit(wish, old, "Send 18 boxes to Una on May 6.").is_err());
        for wish in [
            "Make it shorter, but don't change the date.",
            "Fix this without removing the deadline.",
        ] {
            assert!(check_edit(wish, old, "Send 15 boxes to Una.").is_err());
        }
    }

    #[test]
    fn the_live_gate_rejects_bad_pairs_too() {
        let screen = ScreenContext::default();
        let prefs = Preferences::default();
        for data in [
            include_str!("../../tests/cleanup_pairs.json"),
            include_str!("../../tests/cleanup_pairs_kept.json"),
        ] {
            let pairs: Vec<serde_json::Value> = serde_json::from_str(data).unwrap();
            let mut harm = vec![];
            let mut right = 0;
            let mut used = 0;
            for pair in pairs {
                let local = crate::cleanup::laid_out(
                    pair["s"].as_str().unwrap(),
                    CleanupStyle::Clean,
                    &screen,
                    &prefs,
                );
                let answer = pair["a"].as_str().unwrap();
                let (text, status, reason) = reviewed(
                    &local,
                    answer,
                    &screen,
                    CleanupStrength::Balanced,
                    true,
                    true,
                    "",
                );
                if pair["ok"] == true {
                    right += 1;
                    used += usize::from(status == "used" && reason.is_empty());
                } else if status != "refused" && reason.is_empty() && words(&text) != words(&local)
                {
                    harm.push(format!("{local} -> {text}"));
                }
            }
            println!("Live rewrite gate: {used}/{right}");
            assert!(used * 100 >= right * 90);
            assert!(harm.is_empty(), "{harm:?}");
        }
    }

    fn words(s: &str) -> Vec<String> {
        s.split_whitespace()
            .map(|w| {
                w.trim_matches(|c: char| !c.is_alphanumeric())
                    .to_lowercase()
            })
            .filter(|w| !w.is_empty())
            .collect()
    }
}
