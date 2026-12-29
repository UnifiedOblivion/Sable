//! Checks that survive a change of wording or order. A search for another
//! look is different from a positive finding that a fact changed.
use super::{
    changes, guard, lists,
    tokens::{tokens, Token},
    tongue::Lexicon,
};
use std::collections::HashSet;

const NUMBER: &str = "Keep every number, date, time and unit with its original item";
const CONDITION: &str = "Keep each condition and exception on the same action";
const NEGATION: &str = "Keep the negation on the same action";
const QUESTION: &str = "Keep each question as a question, with no answer";
const NAME: &str = "Keep names and dates unchanged";
const DOUBT: &str = "Keep the speaker's degree of certainty";
const REQUEST: &str = "Keep each request and its context";

pub(super) fn plain(s: &str) -> String {
    s.lines()
        .map(|line| {
            let line = line.trim_start();
            lists::item(line).map_or_else(
                || {
                    line.strip_prefix("- ")
                        .or_else(|| line.strip_prefix("* "))
                        .unwrap_or(line)
                },
                |(_, item)| item,
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn facts(text: &[Token]) -> HashSet<&str> {
    text.iter()
        .filter(|t| t.word.content())
        .map(|w| w.key.as_str())
        .collect()
}

// A day belongs to its month, even when the draft reverses their order.
fn month(ts: &[Token], i: usize) -> Option<usize> {
    // A dot after a day (German "3. Mai") can end a token sentence.
    let month = |j: usize| {
        ts.get(j)
            .and_then(|t| changes::date(&t.key))
            .filter(|d| *d >= 10)
    };
    let after = i
        + 1
        + usize::from(
            ts.get(i + 1)
                .is_some_and(|t| matches!(t.key.as_str(), "of" | "de")),
        );
    month(after).or_else(|| i.checked_sub(1).and_then(month))
}
fn days(ts: &[Token]) -> Vec<(usize, &str)> {
    let mut result: Vec<_> = ts
        .iter()
        .enumerate()
        .filter(|(_, t)| t.number)
        .filter_map(|(i, t)| Some((month(ts, i)?, t.key.as_str())))
        .collect();
    result.sort_unstable();
    result
}

// Ordinals used as list markers can disappear. A changed rank, tense or
// repeated condition needs the same review as any other change in wording.
fn wording_changed(a: &[Token], b: &[Token]) -> bool {
    let ranks = |ts: &[Token]| {
        let listed = ts.iter().take(4).any(|w| {
            matches!(
                w.key.as_str(),
                "things" | "questions" | "steps" | "tasks" | "points" | "items"
            )
        }) && ts.iter().filter(|n| n.ordinal).count() >= 2;
        ts.iter()
            .enumerate()
            .filter(|(i, t)| {
                t.ordinal
                    && month(ts, *i).is_none()
                    && !(t.starts && t.ends)
                    && !(listed && (t.starts || *i > 0 && ts[*i - 1].key == "and"))
            })
            .map(|(_, t)| t.key.clone())
            .collect::<Vec<_>>()
    };
    let future = |ts: &[Token]| {
        ts.iter()
            .filter(|t| matches!(t.key.as_str(), "will" | "werde" | "werden" | "wirst"))
            .count()
            + ts.windows(2)
                .filter(|p| {
                    matches!(
                        (p[0].key.as_str(), p[1].key.as_str()),
                        ("going", "to") | ("va" | "voy" | "van" | "vamos", "a")
                    )
                })
                .count()
    };
    let repeated = |ts: &[Token]| {
        ts.iter()
            .filter(|t| matches!(t.key.as_str(), "when" | "if" | "wenn" | "cuando"))
            .count()
    };
    let changed = |past: &[Token], present: &[Token]| {
        past.iter()
            .filter(|w| w.key.ends_with("ed") && !present.iter().any(|t| t.key == w.key))
            .filter_map(|w| w.key.strip_suffix("ed"))
            .filter(|verb| verb.len() > 2)
            .any(|verb| {
                present.iter().any(|w| {
                    w.key
                        .strip_suffix("ing")
                        .or_else(|| w.key.strip_suffix('s'))
                        .is_some_and(|stem| stem.trim_end_matches('e') == verb)
                })
            })
    };
    ranks(a) != ranks(b)
        || future(a) != future(b)
        || repeated(a) > repeated(b)
        || changed(a, b)
        || changed(b, a)
}

// The short description ("three tasks, first ...") can become three
// instructions. Do not count list labels as amounts, even in a terminal.
fn amounts(ts: &[Token]) -> Vec<(usize, &str)> {
    ts.iter()
        .enumerate()
        .filter(|&(i, t)| {
            if !t.number || t.ordinal && month(ts, i).is_none() {
                return false;
            }
            let next = &ts[i + 1..];
            !(next.iter().take(2).any(|n| {
                matches!(
                    n.key.as_str(),
                    "things" | "topics" | "questions" | "steps" | "tasks" | "points" | "items"
                )
            }) && (i < 4 || next.iter().any(|w| w.ordinal)))
        })
        .map(|(i, t)| (i, t.key.as_str()))
        .collect()
}

fn quantities(a: &[Token], b: &[Token], same: bool) -> Result<(), &'static str> {
    if (a.iter().any(|t| t.ordinal) || b.iter().any(|t| t.ordinal)) && days(a) != days(b) {
        return Err("Keep dates and deadlines unchanged");
    }
    let (x, y) = (amounts(a), amounts(b));
    // "Thirty a month" doesn't specify a currency. Match units to
    // amounts in both directions, including a percent sign or symbol.
    fn units(ts: &[Token]) -> HashSet<(&str, &str)> {
        ts.iter()
            .enumerate()
            .filter(|(_, n)| n.number || n.one)
            .filter_map(|(i, n)| {
                let t = ts.get(i + 1)?;
                let unit = match t.key.as_str() {
                    "min" | "minute" | "minutes" => "min",
                    "mg" | "milligram" | "milligrams" => "mg",
                    "kg" | "kilogram" | "kilograms" => "kg",
                    "km" | "kilometre" | "kilometres" | "kilometer" | "kilometers" => "km",
                    // Between a clock hour and minutes, French h stands for a colon.
                    "h" if ts.get(i + 2).is_some_and(|m| m.number) => return None,
                    "h" | "hour" | "hours" => "h",
                    "milliseconds" | "millisecond" | "ms" => "ms",
                    // In German "um sieben am Bahnhof", am is a preposition.
                    "am" if ts[i.saturating_sub(3)..i].iter().any(|w| w.key == "um") => {
                        return None
                    }
                    "in" if ts.get(i + 2).is_some_and(|w| w.key == "the") => {
                        match ts.get(i + 3)?.key.as_str() {
                            "morning" => "am",
                            "evening" | "afternoon" => "pm",
                            _ => return None,
                        }
                    }
                    u @ ("am" | "pm" | "ml" | "g" | "miles" | "days" | "weeks" | "months"
                    | "years" | "seconds") => u,
                    u if t.word.unit => u,
                    _ => return None,
                };
                Some((if n.one { "#1" } else { n.key.as_str() }, unit))
            })
            .collect()
    }
    if units(a) != units(b) {
        return Err("Keep each unit or currency with its amount. Do not infer a currency");
    }
    if !same {
        for (i, n) in &x {
            if !y.iter().any(|(_, v)| n == v)
                && !b.iter().any(|w| w.key == *n || *n == "#1" && w.one)
            {
                // "At 2, well at 2:30" and "nine, no, nine thirty".
                let corrected = a[*i + 1..]
                    .iter()
                    .take(3)
                    .any(|w| matches!(w.key.as_str(), "no" | "sorry" | "well" | "correction"))
                    && x.iter()
                        .any(|(j, m)| j > i && j - i <= 5 && y.iter().any(|(_, v)| v == m));
                if !corrected {
                    return Err(NUMBER);
                }
            }
        }
        for (_, n) in &y {
            if !a.iter().any(|w| w.key == *n || *n == "#1" && w.one) {
                return Err(NUMBER);
            }
            let times = |values: &[(usize, &str)]| values.iter().filter(|(_, v)| v == n).count();
            if times(&y) > times(&x).max(1) && x.iter().any(|(_, k)| k != n) {
                return Err(NUMBER);
            }
        }
    }
    // An amount may move with its item. A shared word directly before
    // or after it that now identifies a different value is evidence of a
    // swap, even if the sequence of digits is unchanged.
    if x.len() > 1 && y.len() > 1 {
        for (i, n) in &x {
            if !y.iter().any(|(_, v)| v == n) {
                continue;
            }
            for delta in [-1isize, 1, 2] {
                let Some(w) = a.get(i.wrapping_add_signed(delta)) else {
                    continue;
                };
                if w.number || !w.word.content() && w.word.kind != Some("not") {
                    continue;
                }
                if delta == 2
                    && !a[i + 1].word.unit
                    && !matches!(a[i + 1].key.as_str(), "milliseconds" | "millisecond" | "ms")
                {
                    continue;
                }
                let bound = |ts: &[Token], j: usize| {
                    ts.get(j.wrapping_add_signed(delta))
                        .is_some_and(|t| guard::stem(&t.key) == guard::stem(&w.key))
                };
                if !x.iter().any(|(j, v)| v != n && bound(a, *j))
                    && !y.iter().any(|(j, v)| v == n && bound(b, *j))
                    && y.iter().any(|(j, v)| v != n && bound(b, *j))
                {
                    return Err(NUMBER);
                }
            }
        }
    }
    Ok(())
}

fn questions(old: &str, new: &str, lex: &Lexicon) -> bool {
    // A compound question can be split. Conversely, don't let a question
    // mark on a different subject license a statement.
    let asked = |s: &str| {
        guard::sentences(s)
            .into_iter()
            .filter(|t| {
                t.trim_end_matches([' ', '\n', '"', '”', ')'])
                    .ends_with('?')
            })
            .map(|t| {
                facts(&tokens(t, lex))
                    .into_iter()
                    .map(guard::stem)
                    .collect::<HashSet<_>>()
            })
            .collect::<Vec<_>>()
    };
    let was = asked(old);
    if was.is_empty() {
        return true;
    }
    let parts = asked(new);
    let now: HashSet<_> = parts.iter().flatten().collect();
    !parts.is_empty()
        && was
            .iter()
            .all(|q| q.is_empty() || q.iter().any(|s| now.contains(s)))
}

fn names(a: &[Token], b: &[Token], lex: &Lexicon) -> bool {
    let present = |w: &Token| {
        b.iter()
            .any(|t| t.key == w.key || lex.same_letters(&t.key, &w.key))
    };
    a.iter().enumerate().all(|(i, w)| {
        !w.cap
            || changes::date(&w.key).is_some()
            || a.get(i + 1).is_some_and(|t| {
                matches!(
                    t.key.as_str(),
                    "format" | "pattern" | "style" | "design" | "layout" | "spelling"
                )
            }) && !b
                .windows(2)
                .any(|pair| pair[0].cap && pair[1].key == a[i + 1].key && pair[0].key != w.key)
            || !w.word.content()
            || w.number
            || w.word.aside
            || present(w)
            || lex.tongue.code == "de"
                && w.key == "bescheid"
                && a.get(i + 1).is_some_and(|v| {
                    matches!(v.key.as_str(), "sagen" | "geben" | "gesagt" | "gegeben")
                })
            || matches!(
                w.key.as_str(),
                "mr" | "ms"
                    | "mrs"
                    | "dr"
                    | "hi"
                    | "hello"
                    | "hey"
                    | "thanks"
                    | "please"
                    | "okay"
                    | "also"
                    | "so"
            )
    })
}

fn kind(w: &Token) -> Option<&'static str> {
    match w.word.kind {
        Some("maybe" | "probably" | "think") => Some("doubt"),
        Some("never" | "not") => Some("not"),
        k => k,
    }
}

// Treat a marked correction as a withdrawal, never as a negated
// instruction. A real "no wait at the counter" has no such boundaries.
pub(super) fn corrections(source: &str) -> String {
    let mut source = source.to_owned();
    // A restarted question can explicitly withdraw the first question.
    // Require the same beginning on both sides of the aside.
    for cue in [", no actually ", ", no wait ", ", no sorry "] {
        if let Some((left, rest)) = source.split_once(cue) {
            if let Some((aside, right)) = rest.split_once(", ") {
                let before = left
                    .rsplit(['.', '!', '?'])
                    .next()
                    .unwrap_or("")
                    .trim_start();
                if aside.contains("doesn't matter")
                    && before.split_whitespace().count() >= 3
                    && before
                        .split_whitespace()
                        .take(3)
                        .zip(right.split_whitespace())
                        .filter(|(a, b)| a.eq_ignore_ascii_case(b))
                        .count()
                        == 3
                {
                    source = format!("{}{right}", &left[..left.len() - before.len()]);
                }
            }
        }
    }
    let words = source.split_whitespace().collect::<Vec<_>>();
    let mut kept = Vec::new();
    let mut i = 0;
    while i < words.len() {
        if i > 0
            && i + 2 < words.len()
            && words[i - 1].ends_with(',')
            && words[i + 1].ends_with(',')
            && matches!(
                (
                    words[i].to_ascii_lowercase().as_str(),
                    words[i + 1]
                        .trim_end_matches(',')
                        .to_ascii_lowercase()
                        .as_str()
                ),
                ("no", "wait" | "sorry" | "actually" | "espera" | "perdón")
                    | ("nein", "warte" | "halt" | "entschuldigung")
            )
        {
            // The nearest replaced value, with an optional repeated article.
            let article = usize::from(matches!(
                words[i + 2],
                "a" | "an" | "the" | "der" | "die" | "das" | "el" | "la"
            ));
            if i + 2 + article < words.len()
                && (article == 0 || i >= 2 && words[i - 2] == words[i + 2])
                && !matches!(
                    words[i + 2],
                    "it" | "we" | "they" | "I" | "you" | "he" | "she"
                )
            {
                kept.truncate(kept.len().saturating_sub(1 + article));
            }
            i += 2;
            continue;
        }
        kept.push(words[i]);
        i += 1;
    }
    kept.join(" ")
}

// Expand a negative adjective only if its positive root actually follows
// an explicit negative in the selection. Words like "invaluable" and
// "inflammable" do not mean their root's opposite.
fn explicit_negatives(source: &str, draft: &str) -> String {
    let lower = source.to_lowercase();
    draft
        .split_inclusive(char::is_whitespace)
        .map(|token| {
            let word = token.trim_end_matches(|c: char| !c.is_alphabetic());
            let key = word.to_lowercase();
            if matches!(key.as_str(), "taken" | "occupied" | "busy") && lower.contains("not free") {
                return format!("not free{}", &token[word.len()..]);
            }
            if !matches!(
                key.as_str(),
                "invaluable" | "inflammable" | "infamous" | "inhabitable"
            ) {
                for prefix in ["non-", "non", "un", "in", "nicht-", "nicht"] {
                    let Some(root) = key.strip_prefix(prefix).filter(|r| r.len() >= 3) else {
                        continue;
                    };
                    for neg in ["not", "nicht"] {
                        if ["", "been ", "be "].iter().any(|aux| {
                            lower
                                .split(&format!("{neg} {aux}{root}"))
                                .nth(1)
                                .is_some_and(|s| !s.starts_with(char::is_alphabetic))
                        }) {
                            return format!("{neg} {root}{}", &token[word.len()..]);
                        }
                    }
                }
            }
            token.to_owned()
        })
        .collect()
}

fn indirect(ts: &[Token], i: usize) -> bool {
    if ts[i].key == "wenn"
        && i >= 3
        && ts[i - 3].key == "es"
        && ts[i - 2].key == "wäre"
        && matches!(
            ts[i - 1].key.as_str(),
            "gut" | "nett" | "schön" | "hilfreich"
        )
        && ts
            .get(i + 1)
            .is_some_and(|w| matches!(w.key.as_str(), "du" | "ihr" | "sie"))
    {
        return true;
    }
    ts[i].key == "ob"
        || ts[i].key == "if"
            && i > 0
            && !ts[i].starts
            && matches!(
                ts[i - 1].key.as_str(),
                "wondering"
                    | "wonder"
                    | "asking"
                    | "ask"
                    | "see"
                    | "know"
                    | "check"
                    | "tell"
                    | "verify"
                    | "find"
            )
}

fn qualifiers(a: &[Token], b: &[Token], confidence: bool) -> Result<(), &'static str> {
    let has = |ts: &[Token], k: &str| ts.iter().any(|w| kind(w) == Some(k));
    let condition = |ts: &[Token]| {
        ts.iter()
            .enumerate()
            .any(|(i, w)| kind(w) == Some("if") && !indirect(ts, i))
    };
    if condition(a)
        && !condition(b)
        && !b.windows(3).any(|p| {
            matches!(p[0].key.as_str(), "me" | "us") && p[1].key == "know" && p[2].key == "if"
        })
    {
        return Err(CONDITION);
    }
    for k in ["unless", "except", "until"] {
        if has(a, k) && !has(b, k) {
            return Err(CONDITION);
        }
    }
    if has(a, "before")
        && !has(b, "before")
        && !b.iter().any(|w| {
            matches!(
                w.key.as_str(),
                "previous" | "previously" | "prior" | "earlier"
            )
        })
    {
        return Err(CONDITION);
    }
    if has(a, "without")
        && !has(b, "without")
        && !b.iter().any(|w| {
            matches!(
                w.key.as_str(),
                "unlimited" | "unrestricted" | "unconditionally"
            )
        })
    {
        return Err(CONDITION);
    }
    let negative = |ts: &[Token]| {
        has(ts, "not")
            || ts
                .iter()
                .any(|w| matches!(w.key.as_str(), "dont" | "didnt" | "cant" | "shouldnt"))
    };
    let negated = |ts: &[Token]| {
        let mut words = HashSet::new();
        for (i, t) in ts
            .iter()
            .enumerate()
            .filter(|(_, t)| kind(t) == Some("not"))
        {
            for w in ts[i + 1..]
                .iter()
                .take_while(|w| {
                    w.sentence == t.sentence
                        && !w.starts
                        && !matches!(w.key.as_str(), "and" | "but" | "so")
                })
                .filter(|w| w.word.content())
                .take(3)
            {
                words.insert(guard::stem(&w.key));
            }
        }
        words
    };
    if negative(a) && negative(b) {
        let (x, y) = (negated(a), negated(b));
        if x.difference(&y)
            .any(|s| b.iter().any(|t| guard::stem(&t.key) == *s))
            && (y
                .difference(&x)
                .any(|s| a.iter().any(|t| guard::stem(&t.key) == *s))
                && a.len() <= 30
                || a.windows(2).any(|p| {
                    p[0].key == "no"
                        && p[1].word.content()
                        && b.iter().any(|t| t.key == p[1].key)
                        && !y.contains(&guard::stem(&p[1].key))
                }))
        {
            return Err(NEGATION);
        }
    }
    // Ending an activity can be rephrased with "no longer". The shared
    // subject still matters, and the wording change must go to review.
    let ending = a
        .windows(2)
        .any(|p| p[0].key == "done" && p[1].key == "with")
        && b.windows(2)
            .any(|p| p[0].key == "no" && p[1].key == "longer")
        && a.last()
            .is_some_and(|w| w.word.content() && b.iter().any(|t| t.key == w.key));
    if negative(a) != negative(b)
        && !ending
        && !(a.iter().any(|w| w.key == "never")
            && b.iter().any(|w| w.key == "only")
            && b.iter().any(|w| w.ordinal))
    {
        return Err(NEGATION);
    }
    // A polite "could you maybe" or "as you may know" carries no
    // assertion. A tentative figure may instead be marked as approximate.
    if !confidence
        && a.iter().enumerate().any(|(i, w)| {
            kind(w) == Some("doubt")
                && !(i > 0
                    && matches!(a[i - 1].key.as_str(), "you" | "me")
                    && matches!(w.key.as_str(), "maybe" | "may" | "think"))
        })
        && !has(b, "doubt")
        && !b.iter().any(|t| {
            matches!(
                t.key.as_str(),
                "unsure"
                    | "uncertain"
                    | "possibly"
                    | "seems"
                    | "around"
                    | "roughly"
                    | "approximately"
            )
        })
    {
        return Err(DOUBT);
    }
    Ok(())
}

// Meaning carried by short expressions, including comparative bounds,
// conditional negation and degrees of certainty. Match whole words.
fn anchors(old: &str, new: &str, confidence: bool) -> Result<(), &'static str> {
    let lower = |s: &str| {
        format!(
            " {} ",
            s.to_lowercase()
                .replace('’', "'")
                .split(|c: char| !c.is_alphanumeric() && c != '\'')
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        )
    };
    let (a, b) = (lower(old), lower(new));
    let has = |s: &str, words: &[&str]| words.iter().any(|p| s.contains(&format!(" {p} ")));
    let lost = |from: &[&str], to: &[&str]| has(&a, from) && !has(&b, to);
    if (b.contains(" even if ") && !a.contains(" even if ") && a.contains(" if "))
        || a.contains(" if both ") && b.contains(" if either ")
        || a.contains(" before ")
            && !b.replace(" as before ", " ").contains(" before ")
            && b.contains(" after ")
        || lost(&["at least"], &["at least", "minimum", "no less than"])
        || lost(&["at most"], &["at most", "maximum", "no more than"])
        || lost(&["only if"], &["only if", "only when", "only"])
        || lost(
            &["if nothing", "if nobody", "if no one"],
            &[
                "if not",
                "if nothing",
                "if no one",
                "if nobody",
                "if unused",
                "if it isn't",
                "if it is not",
            ],
        )
    {
        return Err(CONDITION);
    }
    let hedges = [
        "not totally sure",
        "not sure",
        "unsure",
        "i think",
        "probably",
    ];
    let disclaimers = [
        "cannot promise",
        "can't promise",
        "cannot guarantee",
        "can't guarantee",
        "no guarantee",
        "no promise",
    ];
    if !confidence
        && has(&a, &hedges)
        && ["i'm certain", "i am certain", "definitely", "i guarantee"]
            .iter()
            .any(|p| has(&b, &[p]) && !has(&a, &[p]))
        || lost(&disclaimers, &disclaimers)
        || !confidence
            && lost(
                &["not sure", "unsure"],
                &[
                    "not sure",
                    "unsure",
                    "uncertain",
                    "not certain",
                    "think",
                    "might",
                    "may",
                    "probably",
                    "maybe",
                ],
            )
    {
        return Err(DOUBT);
    }
    if lost(
        &["most important", "top priority", "highest priority"],
        &["priority", "most important", "comes first"],
    ) {
        return Err("Keep the priority");
    }
    if lost(
        &["tell me", "let me know"],
        &[
            "tell me",
            "let me know",
            "inform me",
            "notify me",
            "report",
            "explain",
        ],
    ) && !a.starts_with(" can you tell me ")
        || lost(
            &["on their own", "on its own"],
            &[
                "on their own",
                "on its own",
                "automatically",
                "automatic",
                "by itself",
                "by themselves",
            ],
        )
    {
        return Err(REQUEST);
    }
    for words in a.split_whitespace().collect::<Vec<_>>().windows(2) {
        if matches!(words[0], "next" | "last" | "this")
            && matches!(
                words[1],
                "second"
                    | "minute"
                    | "hour"
                    | "day"
                    | "night"
                    | "week"
                    | "month"
                    | "year"
                    | "weekend"
            )
            && !b.contains(&format!(" {} {} ", words[0], words[1]))
            && !(words[0] == "next" && b.contains(&format!(" following {} ", words[1])))
            && !(words[0] == "last" && b.contains(&format!(" previous {} ", words[1])))
        {
            return Err("Keep relative dates unchanged");
        }
    }
    Ok(())
}

fn preference(ts: &[Token]) -> Option<&str> {
    let verb = ts.iter().position(|w| {
        matches!(
            w.key.as_str(),
            "prefer" | "choose" | "pick" | "favor" | "favour"
        )
    })?;
    ts[verb + 1..]
        .iter()
        .take(3)
        .find(|w| w.ordinal || w.number)
        .map(|w| w.key.as_str())
}

pub(super) fn requested(
    old: &str,
    new: &str,
    wish: &str,
    translation: bool,
) -> Result<bool, &'static str> {
    let source = Lexicon::of(old);
    let target = Lexicon::of(new);
    let a = tokens(&plain(old), &source);
    let b = tokens(&plain(new), &target);
    let (left, right) = (changes::dates(old), changes::dates(new));
    let named = changes::dates(wish);
    let spelling = wish.contains("spelling") || wish.contains("typo");
    if left != right
        && !(spelling && left.is_empty())
        && (right.is_subset(&left) || !right.difference(&left).all(|k| named.contains(k)))
    {
        return Err("Keep dates and deadlines unchanged");
    }
    let n = tokens(wish, &Lexicon::of(wish));
    if quantities(&a, &b, false).is_err()
        && !amounts(&b)
            .iter()
            .any(|(_, k)| n.iter().any(|w| w.key == *k) && !a.iter().any(|w| w.key == *k))
    {
        return Err(NUMBER);
    }
    if !translation
        && !wish.contains("say ")
        && !wish.contains("answer ")
        && !wish.contains("remove ")
    {
        qualifiers(&a, &b, false)?;
    }
    Ok(true)
}

pub(super) fn inspect(
    old: &str,
    new: &str,
    lex: &Lexicon,
    aligned: bool,
    confidence: bool,
) -> Result<bool, &'static str> {
    if new.trim().is_empty() || new.contains('\0') {
        return Err("Return the full replacement");
    }
    let old = plain(old);
    let mut new = plain(new);
    let old = if old.contains(',') && !aligned {
        corrections(&old)
    } else {
        old
    };
    if !aligned && (old.contains("not ") || old.contains("nicht ")) {
        new = explicit_negatives(&old, &new);
    }
    if new.starts_with("{\"")
        && !old.starts_with("{\"")
        && (new.contains("\"rewrite\"") || new.contains("\"concern\""))
    {
        return Err("Return only the edited text");
    }
    let (a, b) = (tokens(&old, lex), tokens(&new, lex));
    quantities(&a, &b, aligned || guard::numbers_kept(&old, &new))?;
    if changes::final_dates(&old) != changes::dates(&new) {
        return Err("Keep dates and deadlines unchanged");
    }
    if changes::swapped(&a, &b) && !b.iter().any(|t| t.asks) {
        return Err("Keep the original roles, order and attributes");
    }
    if !confidence && !a.iter().enumerate().any(|(i, _)| indirect(&a, i)) {
        if let Some(reason) = changes::relations(&a, &b, lex) {
            return Err(reason);
        }
    }
    if changes::opposite(&a, &b) {
        return Err("Keep the same meaning and direction");
    }
    anchors(&old, &new, confidence)?;
    if preference(&a)
        .zip(preference(&b))
        .is_some_and(|(i, j)| i != j)
    {
        return Err("Keep the same choice");
    }
    let doubt = wording_changed(&a, &b) || changes::reordered_content(&a, &b);
    if aligned {
        return Ok(!doubt);
    }
    if !questions(&old, &new, lex) {
        return Err(QUESTION);
    }
    if !names(&a, &b, lex) {
        return Err(NAME);
    }
    let now = facts(&b);
    qualifiers(&a, &b, confidence)?;
    let negatives = |ts: &[Token]| ts.iter().filter(|t| kind(t) == Some("not")).count();
    if negatives(&a) != negatives(&b) && a.len().abs_diff(b.len()) <= 2 && a.len() <= 30 {
        return Err(NEGATION);
    }
    if let Some(start) = a.first().filter(|t| {
        matches!(
            t.key.as_str(),
            "before" | "after" | "until" | "unless" | "when" | "if"
        )
    }) {
        // A condition shared by a whole list can move above its bullets.
        // The subject of that condition must still be present.
        let clause = a
            .iter()
            .skip(1)
            .take_while(|w| !w.starts)
            .filter(|w| w.word.content() && !w.number)
            .take(4)
            .collect::<Vec<_>>();
        if a.iter().any(|w| w.ends)
            && !clause.is_empty()
            && b.iter().any(|w| w.key == start.key)
            && !clause
                .iter()
                .any(|w| now.iter().any(|s| guard::stem(s) == guard::stem(&w.key)))
        {
            return Err(CONDITION);
        }
    }
    if !b.iter().any(|t| t.asks)
        && !a
            .iter()
            .take(4)
            .map(|t| t.key.as_str())
            .eq(["what", "i", "mean", "is"])
        && a.first().is_some_and(|w| {
            matches!(
                w.key.as_str(),
                "what" | "where" | "why" | "when" | "who" | "which" | "how"
            )
        })
        && b.first().is_none_or(|t| t.key != a[0].key)
    {
        return Err(QUESTION);
    }
    // New context introduced by an adjective or a preposition must
    // not disappear when a polite introduction is shortened.
    for pair in a.windows(2) {
        let noun = &pair[1];
        if !noun.word.content() || noun.number || noun.word.hollow {
            continue;
        }
        if matches!(
            pair[0].key.as_str(),
            "production" | "development" | "fixed" | "rental" | "private"
        ) && !now.contains(pair[0].key.as_str())
            && !(pair[0].key == "development" && now.contains("dev"))
        {
            return Err("Keep the original qualifier");
        }
        if !now.contains(noun.key.as_str())
            && matches!(
                pair[0].key.as_str(),
                "new" | "rental" | "production" | "fixed" | "development" | "private"
            )
            && !now.iter().any(|t| guard::stem(t) == guard::stem(&noun.key))
        {
            return Err("Keep the subject and context");
        }
    }
    // A billing interval or rate belongs to its amount, not another
    // price elsewhere in the same paragraph.
    for (i, n) in amounts(&a) {
        if a.get(i + 1).is_some_and(|w| w.key == "per") {
            if let Some(unit) = a.get(i + 2) {
                if !b.iter().enumerate().any(|(j, t)| {
                    t.key == n && b[j + 1..].iter().take(4).any(|w| w.key == unit.key)
                }) {
                    return Err(NUMBER);
                }
            }
        }
    }
    Ok(!doubt && changes::compare(&old, &new, lex).message.is_empty())
}
