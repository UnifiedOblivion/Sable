//! Compare sentences by their shared words. A sentence can be split,
//! moved or joined. Compare its unmatched words against the whole take
//! before treating them as insertions or omissions.
use super::{
    guard,
    tokens::{tokens, Token},
    tongue::Lexicon,
};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(crate) struct Changes {
    pub message: String,
    pub by_sentence: String,
    differences: HashSet<String>,
    pub orphan: bool,
}

impl Changes {
    pub fn covers(&self, revision: &Self) -> bool {
        !revision.orphan && revision.differences.is_subset(&self.differences)
    }

    fn record(&mut self, kind: &str, items: &[String], context: Option<&Sentence<'_>>) {
        if items.is_empty() {
            return;
        }
        let changed = items
            .iter()
            .filter(|word| self.differences.insert(format!("{kind}:{word}")))
            .map(|word| format!("{word:?}"))
            .collect::<Vec<_>>();
        if !changed.is_empty() {
            let source = context.map_or("no matching source sentence", |s| s.text);
            let location = context.map_or_else(
                || "no matching sentence".into(),
                |s| format!("source sentence {}", s.number),
            );
            let side = if kind == "Missing" {
                "source"
            } else {
                "rewrite"
            };
            self.by_sentence.push_str(&format!(
                " Near {location}, {side} only: {}.",
                changed.join(", ")
            ));
            self.message.push_str(&format!(
                " {kind} {} from {:?}.",
                changed.join(", "),
                source.trim()
            ));
        }
    }
}

fn meaning(w: &Token) -> bool {
    if w.ordinal
        || matches!(
            w.key.as_str(),
            "also" | "however" | "therefore" | "though" | "please" | "otherwise" | "anyway"
        )
    {
        return false;
    }
    w.number
        || (w.word.content() && !w.word.hollow && !w.word.aside)
        || matches!(
            w.word.kind,
            Some(
                "not"
                    | "if"
                    | "never"
                    | "unless"
                    | "only"
                    | "before"
                    | "after"
                    | "except"
                    | "until"
                    | "without"
                    | "must"
                    | "may"
            )
        )
}

fn key(t: &Token) -> String {
    // Equivalents where the style changes the wording, not the object.
    match t.key.as_str() {
        "approximately" | "roughly" | "about" | "around" => "about".into(),
        "start" | "begin" => "start".into(),
        "purchase" | "buy" => "buy".into(),
        "finish" | "complete" => "finish".into(),
        "dev" | "development" => "development".into(),
        "someone" | "somebody" => "someone".into(),
        "anyone" | "anybody" => "anyone".into(),
        "not" | "no" | "dont" => "not".into(),
        _ => guard::stem(&t.key),
    }
}

struct Sentence<'a> {
    number: usize,
    text: &'a str,
    words: Vec<(String, String)>,
}
struct Lines<'a> {
    rows: Vec<Sentence<'a>>,
    index: HashMap<String, Vec<usize>>,
}

impl<'a> Lines<'a> {
    fn new(text: &'a str, lex: &Lexicon) -> Self {
        let mut rows = Vec::new();
        let mut index: HashMap<String, Vec<usize>> = HashMap::new();
        for (index_in_text, s) in guard::sentences(text).into_iter().enumerate() {
            let mut words = Vec::new();
            let mut clause = s.trim().to_lowercase();
            for phrase in [
                "can you tell me ",
                "as you may already know, ",
                "i was wondering if ",
                "in that case, ",
                "you need to ",
                "please do not hesitate to ",
            ] {
                if let Some(rest) = clause.strip_prefix(phrase) {
                    clause = rest.to_owned();
                }
            }
            let parsed = tokens(&clause, lex);
            for (i, t) in parsed.iter().enumerate().filter(|(_, w)| meaning(w)) {
                if t.number
                    && parsed.get(i + 1).is_some_and(|n| {
                        matches!(
                            n.key.as_str(),
                            "things" | "steps" | "questions" | "tasks" | "points"
                        )
                    })
                {
                    continue;
                }
                if i == 1
                    && parsed[0].number
                    && matches!(
                        t.key.as_str(),
                        "things" | "steps" | "questions" | "tasks" | "points"
                    )
                {
                    continue;
                }
                let k = key(t);
                let places = index.entry(k.clone()).or_default();
                if places.last() != Some(&rows.len()) {
                    places.push(rows.len());
                }
                words.push((k, t.key.trim_start_matches('#').to_owned()));
            }
            if !words.is_empty() {
                rows.push(Sentence {
                    number: index_in_text + 1,
                    text: s,
                    words,
                });
            }
        }
        Self { rows, index }
    }
    fn closest(&self, s: &Sentence) -> Option<&Sentence<'a>> {
        let mut scores = HashMap::<usize, usize>::new();
        for (word, _) in &s.words {
            if let Some(matches) = self.index.get(word) {
                for i in matches {
                    *scores.entry(*i).or_default() += 1;
                }
            }
        }
        let (i, _) = scores
            .into_iter()
            .max_by_key(|(i, score)| (*score, std::cmp::Reverse(*i)))?;
        self.rows.get(i)
    }
}

pub(super) fn compare(source: &str, draft: &str, lex: &Lexicon) -> Changes {
    let (a, b) = (Lines::new(source, lex), Lines::new(draft, lex));
    let mut result = Changes::default();
    for (from, to, kind) in [(&a, &b, "Missing"), (&b, &a, "Added")] {
        for s in &from.rows {
            let other = to.closest(s);
            let unmatched = s
                .words
                .iter()
                .filter(|(k, _)| !to.index.contains_key(k))
                .map(|(_, word)| word.clone())
                .collect::<Vec<_>>();
            if other.is_none() && kind == "Added" {
                result.orphan = true;
            }
            let context = if kind == "Added" { other } else { Some(s) };
            result.record(kind, &unmatched, context);
        }
    }
    result
}

/// Compare permutations after removing whole sentences present in both
/// versions. A pair of recipients trading places is different from moving
/// the two complete requests or leading with a condition.
pub(super) fn swapped(a: &[Token], b: &[Token]) -> bool {
    if a.len() != b.len() || a.iter().zip(b).all(|(x, y)| x.key == y.key) {
        return false;
    }
    let mut old = a.iter().map(|w| w.key.as_str()).collect::<Vec<_>>();
    let mut new = b.iter().map(|w| w.key.as_str()).collect::<Vec<_>>();
    old.sort_unstable();
    new.sort_unstable();
    if old != new {
        return false;
    }
    let sentences = |ts: &[Token]| {
        let mut lines = Vec::new();
        for segment in ts.chunk_by(|x, y| x.sentence == y.sentence) {
            lines.push(
                segment
                    .iter()
                    .map(|w| w.key.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
            );
        }
        lines.sort_unstable();
        lines
    };
    if sentences(a) == sentences(b) {
        return false;
    }
    if a.chunk_by(|x, y| x.sentence == y.sentence)
        .zip(b.chunk_by(|x, y| x.sentence == y.sentence))
        .all(|(left, right)| {
            left.len() == right.len()
                && left.iter().enumerate().any(|(i, w)| {
                    (i == 0
                        || matches!(
                            w.key.as_str(),
                            "if" | "unless"
                                | "when"
                                | "before"
                                | "after"
                                | "until"
                                | "because"
                                | "for"
                        )
                        || matches!(
                            left[0].key.as_str(),
                            "for" | "if" | "when" | "before" | "after" | "until" | "because"
                        ))
                        && left[i..]
                            .iter()
                            .chain(&left[..i])
                            .zip(right)
                            .all(|(x, y)| x.key == y.key)
                })
        })
    {
        return false;
    }
    let moved = a.iter().zip(b).filter(|(x, y)| x.key != y.key).count();
    moved <= 4
        || a.iter().zip(b).any(|(x, y)| {
            x.key != y.key
                && (x.number || x.cap || x.word.person.is_some() || x.word.kind == Some("not"))
        })
}

/// In a near-copy, moving a name or noun across a verb can reverse the
/// roles even when pronouns, filler or verb endings also changed. Ask for
/// review. Reordering intact sentences is still allowed.
pub(super) fn reordered_content(old: &[Token], new: &[Token]) -> bool {
    fn anchors(text: &[Token]) -> impl Iterator<Item = &Token> {
        text.iter()
            .filter(|t| t.word.content() && !t.word.hollow && !t.word.aside && !t.ordinal)
    }
    let (mut a, mut b) = (anchors(old), anchors(new));
    let mut changed = Vec::new();
    loop {
        match (a.next(), b.next()) {
            (Some(x), Some(y)) if x.key == y.key => continue,
            (Some(x), Some(y)) => {
                let (left, right) = (guard::stem(&x.key), guard::stem(&y.key));
                if left != right {
                    changed.push(((left, x.sentence), (right, y.sentence)));
                    if changed.len() > 4 {
                        return false;
                    }
                }
            }
            (None, None) => break,
            _ => return false,
        }
    }
    if changed.len() < 2 {
        return false;
    }
    changed.iter().enumerate().any(|(i, (x, y))| {
        changed[i + 1..]
            .iter()
            .any(|(u, v)| x.0 == v.0 && y.0 == u.0 && (x.1 == u.1 || y.1 == v.1))
    }) || {
        // Moving a subject to the following sentence can leave the
        // other words in order, displaced by one place.
        let first = &changed[0].0;
        let last = &changed[changed.len() - 1].1;
        first.0 == last.0 && first.1 != last.1 && changed.windows(2).all(|p| p[0].1 == p[1].0)
    }
}

/// In a close copy the surrounding sentence identifies the role, even if
/// its subject or modifier still appears in another sentence.
pub(super) fn relations(old: &[Token], new: &[Token], lex: &Lexicon) -> Option<&'static str> {
    let has = |ts: &[Token], key: &str| ts.iter().any(|w| w.key == key);
    if has(old, "du") && !has(new, "du") && has(new, "sie")
        || has(old, "sie") && !has(new, "sie") && has(new, "du")
    {
        return Some("Keep the original form of address");
    }
    if new.first().is_some_and(|w| {
        matches!(w.key.as_str(), "yes" | "sí" | "sì" | "oui" | "ja") && !has(old, &w.key)
    }) {
        return Some("Keep each question as a question, with no answer");
    }
    let content = |ts: &[Token]| {
        ts.iter()
            .filter(|t| t.word.content() && !t.word.hollow)
            .map(|t| t.key.clone())
            .collect::<Vec<_>>()
    };
    let (mut x, mut y) = (content(old), content(new));
    if x != y && x.len() >= 2 && old.len().abs_diff(new.len()) <= 2 {
        let moves = x.iter().zip(&y).filter(|(a, b)| a != b).count();
        x.sort_unstable();
        y.sort_unstable();
        if x == y && moves == 2 && old.len() != new.len() && !old.iter().any(|t| t.ordinal) {
            return Some("Keep the original roles, order and attributes");
        }
        if x.len() == y.len() + 1
            && old.len() == new.len() + 1
            && old.iter().all(|w| new.iter().any(|t| t.key == w.key))
            && !old.windows(2).any(|p| p[0].key == p[1].key)
        {
            for pair in old.windows(2) {
                if pair[0].word.content()
                    && pair[1].word.content()
                    && pair
                        .iter()
                        .any(|w| x.iter().filter(|k| **k == w.key).count() > 1)
                    && !new
                        .windows(2)
                        .any(|p| p[0].key == pair[0].key && p[1].key == pair[1].key)
                {
                    return Some("Keep each modifier with its original subject");
                }
            }
        }
    }
    let clauses = |a: &Token, b: &Token| a.sentence == b.sentence;
    let a = old.chunk_by(clauses);
    let b = new.chunk_by(clauses).collect::<Vec<_>>();
    let roles = |s: &[Token]| s.iter().filter_map(|t| t.word.person).collect::<Vec<_>>();
    let bounds = |s: &[Token]| {
        s.iter()
            .filter_map(|t| t.word.kind)
            .filter(|k| {
                matches!(
                    *k,
                    "until"
                        | "after"
                        | "before"
                        | "only"
                        | "should"
                        | "will"
                        | "must"
                        | "can"
                        | "without"
                )
            })
            .collect::<Vec<_>>()
    };
    for left in a {
        let common = |right: &&[Token]| {
            left.iter()
                .filter(|w| right.iter().any(|t| t.key == w.key))
                .count()
        };
        let Some(right) = b.iter().max_by_key(|row| common(row)) else {
            continue;
        };
        if left.len() == right.len()
            && left.len() >= 3
            && left.iter().zip(*right).any(|(w, t)| {
                w.key != t.key
                    && w.word.content()
                    && t.word.content()
                    && new.iter().any(|u| u.key == w.key)
                    && old.iter().any(|u| u.key == t.key)
            })
            && left
                .iter()
                .zip(*right)
                .filter(|(w, t)| w.key != t.key)
                .count()
                <= 2
            && !right.iter().any(|t| t.asks)
        {
            return Some("Keep the original roles, order and attributes");
        }
        if common(right) * 4 < left.len() * 3 || left.len().abs_diff(right.len()) > 2 {
            continue;
        }
        let (p, q) = (roles(left), roles(right));
        if !p.is_empty()
            && !q.is_empty()
            && p != q
            && p.len() == q.len()
            && !left.iter().any(|t| t.word.kind == Some("think"))
        {
            return Some("Keep the original speaker and recipient");
        }
        let (x, y) = (bounds(left), bounds(right));
        if !x.is_empty()
            && !y.is_empty()
            && x != y
            && x.len() == y.len()
            && x.iter().any(|k| !y.contains(k))
        {
            return Some("Keep conditions and obligations on the same action");
        }
        if left.len() == right.len() {
            let diff = left
                .iter()
                .zip(*right)
                .filter(|(w, t)| w.key != t.key)
                .collect::<Vec<_>>();
            if diff.len() == 1 {
                let (w, t) = diff[0];
                if lex.groups.iter().any(|g| {
                    g.iter().any(|l| l.contains(&w.key.as_str()))
                        && g.iter()
                            .any(|l| l.contains(&t.key.as_str()) && !l.contains(&w.key.as_str()))
                }) {
                    return Some("Keep the tense and direction");
                }
            }
        }
    }
    None
}

pub(super) fn date(s: &str) -> Option<usize> {
    [
        "today heute hoy",
        "tomorrow morgen mañana",
        "yesterday gestern ayer",
        "monday montag lunes",
        "tuesday dienstag martes",
        "wednesday mittwoch miércoles",
        "thursday donnerstag jueves",
        "friday freitag viernes",
        "saturday samstag sábado",
        "sunday sonntag domingo",
        "january januar enero",
        "february februar febrero",
        "march märz marzo",
        "april abril",
        "may mai mayo",
        "june juni junio",
        "july juli julio",
        "august agosto",
        "september septiembre",
        "october oktober octubre",
        "november noviembre",
        "december dezember diciembre",
    ]
    .iter()
    .position(|names| names.split_whitespace().any(|n| n == s))
}

pub(super) fn dates(source: &str) -> HashSet<usize> {
    source
        .split(|c: char| !c.is_alphabetic())
        .filter_map(|s| {
            if s == "may" {
                return None;
            }
            date(&s.to_lowercase())
        })
        .collect()
}

pub(super) fn final_dates(source: &str) -> HashSet<usize> {
    let mut kept = HashSet::new();
    for sentence in guard::sentences(source) {
        let mut previous = None;
        let mut correcting = false;
        for w in sentence
            .split(|c: char| !c.is_alphabetic())
            .filter(|s| !s.is_empty())
        {
            let k = w.to_lowercase();
            if matches!(
                k.as_str(),
                "sorry" | "correction" | "perdón" | "entschuldigung" | "nein" | "anzi"
            ) {
                correcting = true;
            }
            if let Some(d) = date(&k).filter(|_| w != "may") {
                if correcting {
                    if let Some(last) = previous {
                        kept.remove(&last);
                    }
                }
                kept.insert(d);
                previous = Some(d);
                correcting = false;
            }
        }
    }
    kept
}

pub(super) fn opposite(a: &[Token], b: &[Token]) -> bool {
    let contains = |ts: &[Token], key: &str| ts.iter().any(|t| t.key == key);
    [
        ("positive", "negative"),
        ("agree", "disagree"),
        ("increase", "decrease"),
        ("left", "right"),
        ("less", "more"),
        ("minimum", "maximum"),
        ("enable", "disable"),
        ("before", "after"),
        ("open", "closed"),
        ("only", "also"),
        ("must", "may"),
        ("all", "some"),
        ("and", "or"),
        ("links", "rechts"),
        ("vor", "nach"),
        ("weniger", "mehr"),
        ("antes", "después"),
        ("subimos", "bajamos"),
    ]
    .iter()
    .any(|&(x, y)| {
        let first = |s: &str| contains(a, s) && !contains(b, s);
        let second = |s: &str| contains(b, s) && !contains(a, s);
        first(x) && second(y) || first(y) && second(x)
    })
}
