//! Whether a model's text still says what the speaker said.
//!
//! A model may take out what was never meant to be written and nothing else.
//! These checks decide if its answer is used, sentence by sentence where one
//! part of it is at fault.
use super::speech::{key_slice, number_word};
use platform_win::preferences::CleanupStrength;
use std::collections::BTreeSet;

fn key(word: &str) -> String {
    key_slice(word.trim_matches(|c| {
        matches!(
            c,
            '"' | '“' | '”' | '‘' | '(' | ')' | '[' | ']' | '*' | '•' | '\''
        )
    }))
    .to_lowercase()
    .replace('’', "'")
}

fn keys(text: &str) -> Vec<String> {
    text.split_whitespace().map(key).collect()
}

/// A word without its ending, so "moving" and "move" are one word.
pub(super) fn stem(word: &str) -> String {
    let w = word.trim_matches(|c: char| !c.is_alphanumeric());
    let w = w.strip_suffix("'s").unwrap_or(w);
    if w.contains(|c: char| c.is_ascii_digit()) {
        return w.to_owned();
    }
    let cut = ["ing", "ed", "es", "s"]
        .iter()
        .find_map(|s| w.strip_suffix(s).filter(|r| r.len() >= 3))
        .unwrap_or(w);
    let cut = cut
        .strip_suffix('e')
        .filter(|r| r.len() >= 3)
        .unwrap_or(cut);
    let b = cut.as_bytes();
    let doubled = b.len() >= 4
        && b[b.len() - 1] == b[b.len() - 2]
        && b[b.len() - 1].is_ascii_alphabetic()
        && !matches!(b[b.len() - 1], b's' | b'l' | b'e' | b'o');
    cut[..cut.len() - usize::from(doubled)].to_owned()
}

/// Words that build a sentence and carry no point of their own.
fn function(word: &str) -> bool {
    matches!(
        word,
        "" | "a"
            | "am"
            | "an"
            | "and"
            | "any"
            | "are"
            | "as"
            | "at"
            | "be"
            | "but"
            | "by"
            | "can"
            | "did"
            | "do"
            | "for"
            | "get"
            | "got"
            | "had"
            | "has"
            | "he"
            | "her"
            | "hey"
            | "hi"
            | "him"
            | "his"
            | "how"
            | "i"
            | "i'd"
            | "i'll"
            | "i'm"
            | "i've"
            | "if"
            | "in"
            | "is"
            | "it"
            | "it's"
            | "its"
            | "let"
            | "let's"
            | "may"
            | "me"
            | "my"
            | "no"
            | "nor"
            | "not"
            | "now"
            | "of"
            | "oh"
            | "ok"
            | "on"
            | "one"
            | "ones"
            | "or"
            | "our"
            | "out"
            | "she"
            | "so"
            | "that's"
            | "the"
            | "there's"
            | "to"
            | "too"
            | "up"
            | "us"
            | "was"
            | "we"
            | "we'd"
            | "we'll"
            | "we're"
            | "we've"
            | "who"
            | "why"
            | "yes"
            | "yet"
            | "you"
            | "you're"
            | "maybe"
            | "might"
            | "must"
            | "never"
            | "only"
            | "perhaps"
            | "possibly"
            | "probably"
            | "unless"
            | "until"
            | "without"
            | "please"
            | "think"
            | "guess"
    ) || word.ends_with("n't")
        || PLAIN.contains(&word)
}

/// Longer words a cleanup may drop or change without losing what was said.
const PLAIN: &[&str] = &[
    "about",
    "actually",
    "after",
    "again",
    "also",
    "basically",
    "because",
    "been",
    "before",
    "being",
    "could",
    "does",
    "doing",
    "done",
    "each",
    "even",
    "from",
    "going",
    "gonna",
    "have",
    "having",
    "here",
    "into",
    "just",
    "kind",
    "like",
    "literally",
    "mean",
    "more",
    "most",
    "much",
    "okay",
    "really",
    "right",
    "should",
    "some",
    "sort",
    "such",
    "than",
    "that",
    "their",
    "them",
    "then",
    "there",
    "these",
    "they",
    "thing",
    "things",
    "this",
    "those",
    "very",
    "want",
    "well",
    "were",
    "what",
    "when",
    "where",
    "which",
    "while",
    "will",
    "with",
    "would",
    "yeah",
    "your",
];

/// The words of a text that carry its points, by stem.
fn content(words: &[String]) -> BTreeSet<String> {
    words
        .iter()
        .filter(|w| !function(w) && !super::is_filler(w))
        .map(|w| stem(w))
        .filter(|w| !w.is_empty())
        .collect()
}

/// True when `words[i]` sits inside a 1..=8-word stretch that is immediately
/// repeated (a spoken stutter/restart where the first copy was taken back).
fn repeated_at(words: &[String], i: usize) -> bool {
    (1..=8usize).any(|len| {
        (i.saturating_sub(len - 1)..=i).any(|start| {
            start + 2 * len <= words.len()
                && words[start..start + len] == words[start + len..start + 2 * len]
        })
    })
}

/// Whether a spoken correction starts at `i`. `strong` ones reach further
/// back than the word before them.
fn correction(words: &[String], i: usize) -> Option<bool> {
    let at = |j: usize| words.get(j).map_or("", String::as_str);
    match (at(i), at(i + 1)) {
        ("no", "wait" | "sorry" | "actually" | "make")
        | ("wait", "no")
        | ("sorry", "no")
        | ("scratch" | "strike", "that")
        | ("make", "that")
        | ("or", "rather")
        | ("i", "meant") => Some(true),
        ("no" | "sorry" | "actually" | "rather" | "wait" | "correction", _) | ("i", "mean") => {
            Some(false)
        }
        _ => None,
    }
}

/// Words that turn or limit what is said, by what they do. "Isn't" and "not"
/// are one kind, "might" and "maybe" another.
fn kind(raw: &[&str], words: &[String], i: usize) -> Option<&'static str> {
    let w = words[i].as_str();
    let next = words.get(i + 1).map_or("", String::as_str);
    Some(match w {
        "no" if correction(words, i) == Some(true)
            || raw[i].ends_with(',') && i > 0 && raw[i - 1].ends_with(',') =>
        {
            return None
        }
        "no" | "not" | "none" | "nothing" | "nobody" | "neither" | "nor" | "cannot" => "not",
        _ if w.ends_with("n't") => "not",
        "never" => "never",
        "without" => "without",
        "unless" => "unless",
        "except" => "except",
        "only" => "only",
        "until" | "till" => "until",
        "before" => "before",
        "after" => "after",
        "if" | "whether" => "if",
        "must" => "must",
        "may" if raw[i].starts_with('M') && (i > 0 || next.starts_with(char::is_numeric)) => {
            return None
        }
        "might" | "may" | "maybe" | "perhaps" | "possibly" => "maybe",
        "probably" | "likely" => "probably",
        "think" | "guess" | "suppose" | "believe" if i > 0 && words[i - 1] == "i" => "think",
        _ => return None,
    })
}

struct Text<'a> {
    raw: Vec<&'a str>,
    words: Vec<String>,
    /// The clause each word is in.
    clause: Vec<usize>,
}

impl<'a> Text<'a> {
    fn new(text: &'a str) -> Self {
        let raw: Vec<_> = text.split_whitespace().collect();
        let words = keys(text);
        let mut at = 0;
        let clause = raw
            .iter()
            .zip(&words)
            .map(|(r, w)| {
                if matches!(w.as_str(), "and" | "but" | "so" | "because") {
                    at += 1;
                }
                let own = at;
                if r.trim_end_matches(['"', '”', ')'])
                    .ends_with([',', '.', '?', '!', ';', ':', '—', '–'])
                {
                    at += 1;
                }
                own
            })
            .collect();
        Self { raw, words, clause }
    }

    fn kinds(&self) -> Vec<(usize, &'static str)> {
        (0..self.words.len())
            .filter_map(|i| kind(&self.raw, &self.words, i).map(|k| (i, k)))
            .collect()
    }

    /// What the word at `i` turns or limits: the next points of its clause,
    /// or the ones before it where it closes the clause.
    fn scope(&self, i: usize) -> Vec<String> {
        let own = |j: &usize| self.clause[*j] == self.clause[i] && !function(&self.words[*j]);
        let next: Vec<_> = (i + 1..self.words.len())
            .take_while(|&j| self.clause[j] == self.clause[i])
            .filter(own)
            .take(4)
            .map(|j| stem(&self.words[j]))
            .collect();
        if !next.is_empty() {
            return next;
        }
        (0..i)
            .rev()
            .filter(own)
            .take(2)
            .map(|j| stem(&self.words[j]))
            .collect()
    }

    fn has(&self, word: &str) -> bool {
        self.words.iter().any(|w| !function(w) && stem(w) == word)
    }

    /// Whether a clause that holds `word` also holds a word of one of `kinds`.
    fn bound(&self, word: &str, kinds: &[(usize, &'static str)], like: &str) -> bool {
        self.words.iter().enumerate().any(|(j, w)| {
            !function(w)
                && stem(w) == word
                && kinds
                    .iter()
                    .any(|&(i, k)| same_kind(like, k) && self.clause[i] == self.clause[j])
        })
    }
}

/// "I think" is kept by any other word of doubt.
fn same_kind(was: &str, now: &str) -> bool {
    was == now || was == "think" && matches!(now, "maybe" | "probably")
}

/// Every word that turns or limits a meaning still sits with the words it
/// was said about, and none arrived that was not said. A point made twice
/// may be made once.
fn scopes_kept(was: &Text<'_>, now: &Text<'_>) -> bool {
    let (a, b) = (was.kinds(), now.kinds());
    a.iter().all(|&(i, k)| {
        let scope = was.scope(i);
        if scope.is_empty() {
            return b.iter().any(|&(_, x)| same_kind(k, x));
        }
        let left: Vec<_> = scope.iter().filter(|w| now.has(w)).collect();
        !left.is_empty() && left.iter().all(|w| now.bound(w, &b, k))
    }) && b.iter().all(|&(i, k)| {
        let scope = now.scope(i);
        a.iter().any(|&(_, x)| same_kind(x, k))
            && (scope.is_empty() || scope.iter().any(|w| was.bound(w, &a, k)))
            || k != "think" && {
                // "Might" for "I think" is still doubt, never the reverse.
                matches!(k, "maybe" | "probably") && a.iter().any(|&(_, x)| x == "think")
            }
    })
}

/// The looser test for a style that rewrites: each kind of word as often as
/// it was meant, never more often than it was said.
fn counts_kept(was: &Text<'_>, now: &Text<'_>) -> bool {
    let count = |v: &[(usize, &str)], k: &str| v.iter().filter(|x| x.1 == k).count();
    let of = |t: &Text<'_>| -> Vec<_> {
        t.kinds()
            .into_iter()
            .filter(|&(_, k)| k != "think")
            .collect()
    };
    let (a, b) = (of(was), of(now));
    a.iter().all(|&(_, k)| {
        let meant = a
            .iter()
            .filter(|&&(i, x)| x == k && !repeated_at(&was.words, i))
            .count()
            .max(1);
        count(&b, k) >= meant
    }) && b.iter().all(|&(_, k)| count(&b, k) <= count(&a, k))
}

/// A question that was asked is still asked, and never answered.
fn questions_kept(input: &str, output: &str) -> bool {
    let asked = |text: &str| -> Vec<BTreeSet<String>> {
        sentences(text)
            .into_iter()
            .filter(|s| {
                s.trim_end_matches(['"', '”', ')', ' ', '\n'])
                    .ends_with('?')
            })
            .map(|s| content(&keys(s)))
            .collect()
    };
    let now = asked(output);
    asked(input).iter().all(|q| {
        now.iter()
            .any(|n| q.is_empty() || q.iter().filter(|w| n.contains(*w)).count() * 2 >= q.len())
    })
}

fn long_enough(was: usize, now: usize, strength: CleanupStrength) -> bool {
    // A take with restarts and repeats can lose half its words and keep
    // all it said. Less than two fifths left is a summary, not a cleanup.
    // Joining repeated points takes out more.
    if strength == CleanupStrength::Thorough {
        was < 12 || now * 10 >= was * 3
    } else {
        was < 12 || now * 5 >= was * 2
    }
}

/// Whether a rewrite in any style kept each negation, condition, doubt and
/// question of the take, and enough of its length to be the same text.
pub fn preserves_intent(input: &str, output: &str) -> bool {
    let (was, now) = (Text::new(input), Text::new(output));
    long_enough(was.words.len(), now.words.len(), CleanupStrength::Balanced)
        && questions_kept(input, output)
        && (scopes_kept(&was, &now) || counts_kept(&was, &now))
}

/// The stricter test for the Default style, which cleans and never
/// rewrites: the meaning holds as above, and the words that carry what was
/// said are still there.
pub fn keeps_what_was_said(input: &str, output: &str) -> bool {
    keeps_meaning(input, output, CleanupStrength::Balanced)
}

fn keeps_meaning(input: &str, output: &str, strength: CleanupStrength) -> bool {
    let (was, now) = (Text::new(input), Text::new(output));
    long_enough(was.words.len(), now.words.len(), strength)
        && questions_kept(input, output)
        && scopes_kept(&was, &now)
        && names_kept(&was, &now)
        && nothing_added(&was, &now)
        && points_kept(&was, &now, strength)
}

/// Letters and digits of the whole text, so "Eleven Labs" holds "ElevenLabs".
fn run_together(words: &[String]) -> String {
    words
        .iter()
        .flat_map(|w| w.chars())
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn plain(word: &str) -> String {
    word.strip_suffix("'s")
        .unwrap_or(word)
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// Whether a spoken correction right after `i` could have taken it back.
fn withdrawn(words: &[String], i: usize) -> bool {
    (i + 1..words.len().min(i + 9)).any(|j| match correction(words, j) {
        Some(true) => true,
        Some(false) => j <= i + 2,
        None => false,
    })
}

/// Even a short name or acronym may carry the point of a sentence. The
/// content ratio alone overlooks "Pat", "QA" and one name in a long take.
fn names_kept(was: &Text<'_>, now: &Text<'_>) -> bool {
    let joined = run_together(&now.words);
    let mut initial = true;
    for (i, token) in was.raw.iter().enumerate() {
        let word = token.trim_matches(|c: char| !c.is_alphanumeric());
        let lower = &was.words[i];
        let named = word.starts_with(char::is_uppercase)
            && (!initial || lower.len() <= 3 || word.chars().skip(1).any(char::is_uppercase))
            && word.len() >= 2
            && !function(lower)
            && !lower.starts_with("i'");
        let name = plain(lower);
        if named
            && !withdrawn(&was.words, i)
            && !now.words.iter().any(|w| plain(w) == name)
            && !(name.len() >= 4 && joined.contains(&name))
        {
            return false;
        }
        initial = token
            .trim_end_matches(['"', '”', ')'])
            .ends_with(['.', '!', '?', ':'])
            || matches!(*token, "•" | "-");
    }
    true
}

/// A cleanup brings no name and next to no point of its own. An answer to a
/// question, or a poem that was asked for, brings many.
fn nothing_added(was: &Text<'_>, now: &Text<'_>) -> bool {
    let joined = run_together(&was.words);
    let said = content(&was.words);
    let mut new = 0;
    let mut initial = true;
    for (i, token) in now.raw.iter().enumerate() {
        let word = token.trim_matches(|c: char| !c.is_alphanumeric());
        let lower = &now.words[i];
        let own = !function(lower)
            && !lower.contains(|c: char| c.is_ascii_digit())
            && !number_word(lower)
            && !said.contains(&stem(lower))
            && !joined.contains(&plain(lower));
        if own {
            if !initial && word.starts_with(char::is_uppercase) {
                return false;
            }
            new += 1;
        }
        if i == 0 && matches!(lower.as_str(), "sure" | "certainly" | "here's" | "sorry") && own {
            return false;
        }
        initial = token
            .trim_end_matches(['"', '”', ')'])
            .ends_with(['.', '!', '?', ':'])
            || matches!(*token, "•" | "-");
    }
    new <= 1 || new * 8 <= said.len()
}

/// Of the words that carry what was said, nearly all are still there, and no
/// clause lost more than half of its own. Dropping a repeat loses none, since
/// the word is kept where it was said again. Rewording a tangled sentence
/// loses a few. Dropping a point loses its words.
fn points_kept(was: &Text<'_>, now: &Text<'_>, strength: CleanupStrength) -> bool {
    let left = content(&now.words);
    let joined = run_together(&now.words);
    // "Fifty dollars" is all there in "$50".
    let signed = now.raw.iter().any(|w| w.contains(['$', '€', '£', '%']));
    let mut seen = BTreeSet::new();
    let mut kept = 0;
    let mut clause = (0, 0);
    let mut whole = true;
    let mut at = usize::MAX;
    for (i, w) in was.words.iter().enumerate() {
        if was.clause[i] != at {
            whole &= clause.0 * 2 >= clause.1;
            clause = (0, 0);
            at = was.clause[i];
        }
        if function(w)
            || super::is_filler(w)
            || number_word(w)
            || w.contains(|c: char| c.is_ascii_digit())
            || matches!(
                w.as_str(),
                "scratch" | "strike" | "wait" | "sorry" | "correction"
            )
            || signed && matches!(w.as_str(), "dollars" | "euros" | "pounds" | "percent")
            || withdrawn(&was.words, i)
        {
            continue;
        }
        let word = stem(w);
        let there = left.contains(&word) || word.len() >= 5 && joined.contains(&word);
        clause.0 += usize::from(there);
        clause.1 += 1;
        if seen.insert(word) {
            kept += usize::from(there);
        }
    }
    whole &= clause.0 * 2 >= clause.1;
    let floor = if strength == CleanupStrength::Thorough {
        8
    } else {
        9
    };
    whole && kept * 10 >= seen.len() * floor
}

struct Number {
    word: usize,
    value: String,
    /// "One" and "first" are as often pronouns and openers as numbers.
    soft: bool,
}

fn word_value(word: &str) -> Option<u64> {
    Some(match word {
        "zero" => 0,
        "one" => 1,
        "two" => 2,
        "three" => 3,
        "four" => 4,
        "five" => 5,
        "six" => 6,
        "seven" => 7,
        "eight" => 8,
        "nine" => 9,
        "ten" => 10,
        "eleven" => 11,
        "twelve" => 12,
        "thirteen" => 13,
        "fourteen" => 14,
        "fifteen" => 15,
        "sixteen" => 16,
        "seventeen" => 17,
        "eighteen" => 18,
        "nineteen" => 19,
        "twenty" => 20,
        "thirty" => 30,
        "forty" => 40,
        "fifty" => 50,
        "sixty" => 60,
        "seventy" => 70,
        "eighty" => 80,
        "ninety" => 90,
        _ => return None,
    })
}

fn ordinal(word: &str) -> Option<u64> {
    const NAMES: [&str; 12] = [
        "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth",
        "tenth", "eleventh", "twelfth",
    ];
    NAMES.iter().position(|n| *n == word).map(|i| i as u64 + 1)
}

/// The values of a run of number words: "twenty five" is 25, "three thirty"
/// is 3 and 30 as in 3:30, and "twenty twenty six" is 2026.
fn run_values(run: &[&str]) -> Vec<String> {
    let mut values: Vec<u64> = Vec::new();
    // The value being built, and the unit the next word must stay under.
    let mut open: Option<(u64, u64)> = None;
    for word in run {
        match *word {
            "hundred" | "thousand" | "million" => {
                let scale = match *word {
                    "hundred" => 100,
                    "thousand" => 1000,
                    _ => 1_000_000,
                };
                let v = open.take().map_or(1, |(v, _)| v);
                // "Two thousand five hundred": only the last part is scaled.
                let part = v % 1000;
                let v = if scale == 100 && v >= 1000 && part > 0 {
                    v - part + part * 100
                } else {
                    v * scale
                };
                open = Some((v, scale));
            }
            word => {
                let Some(n) = word_value(word) else { continue };
                open = Some(match open {
                    Some((v, under)) if n < under && n > 0 => {
                        let under = if n >= 20 { 10 } else { 0 };
                        (v + n, under)
                    }
                    other => {
                        values.extend(other.map(|(v, _)| v));
                        (n, if n >= 20 { 10 } else { 0 })
                    }
                });
            }
        }
    }
    values.extend(open.map(|(v, _)| v));
    if values.len() == 2 && (18..=21).contains(&values[0]) && (10..100).contains(&values[1]) {
        return vec![format!("{}{}", values[0], values[1])];
    }
    if values.len() >= 3 && values.iter().all(|v| *v < 10) {
        return vec![values.iter().map(u64::to_string).collect()];
    }
    values.iter().map(u64::to_string).collect()
}

/// Each number of a text in order, whether it was written in digits or in
/// words. The mark that opens a list item is no number.
fn numbers(text: &str) -> Vec<Number> {
    let mut found = Vec::new();
    let mut at = 0;
    for line in text.lines() {
        let tokens: Vec<_> = line.split_whitespace().collect();
        let mut i = 0;
        while i < tokens.len() {
            let token = tokens[i];
            let word = at + i;
            if i == 0
                && token
                    .strip_suffix(['.', ')'])
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
                && tokens.len() > 1
            {
                i += 1;
                continue;
            }
            if token.contains(char::is_numeric) {
                let chars: Vec<char> = token.chars().collect();
                let digit = |j: usize| chars.get(j).is_some_and(|c| c.is_numeric());
                let mut value = String::new();
                for j in 0..=chars.len() {
                    if digit(j) {
                        value.push(chars[j]);
                    } else if chars.get(j) == Some(&',')
                        && !value.is_empty()
                        && (1..=3).all(|n| digit(j + n))
                        && !digit(j + 4)
                    {
                        // 1,250 is one number.
                    } else if !value.is_empty() {
                        found.push(Number {
                            word,
                            value: std::mem::take(&mut value),
                            soft: false,
                        });
                    }
                }
                i += 1;
                continue;
            }
            let start = i;
            let mut run: Vec<String> = Vec::new();
            while i < tokens.len() {
                let w = key(tokens[i]);
                let parts: Vec<_> = w.split('-').collect();
                if parts.iter().all(|p| number_word(p)) {
                    run.extend(parts.iter().map(|p| p.to_string()));
                } else if !(w == "and"
                    && run
                        .last()
                        .is_some_and(|l| matches!(l.as_str(), "hundred" | "thousand"))
                    && tokens.get(i + 1).is_some_and(|n| number_word(&key(n))))
                {
                    break;
                }
                i += 1;
                if tokens[i - 1].ends_with([',', '.', '?', '!', ';', ':']) {
                    break;
                }
            }
            if i == start {
                if let Some(n) = ordinal(&key(token)) {
                    found.push(Number {
                        word,
                        value: n.to_string(),
                        soft: true,
                    });
                }
                i += 1;
                continue;
            }
            let run: Vec<_> = run.iter().map(String::as_str).collect();
            let soft = run == ["one"];
            for value in run_values(&run) {
                found.push(Number { word, value, soft });
            }
        }
        at += tokens.len();
    }
    found
}

/// Whether a cleanup kept the take's numbers: each one it has was said, in
/// the order it was said, and each one said is still there. A number may go
/// only where the speaker took it back in the next breath ("at 3, no, 4") or
/// said the same thing of it again. "Three" and "3" are one number.
pub fn numbers_kept(original: &str, cleaned: &str) -> bool {
    let (was, now) = (numbers(original), numbers(cleaned));
    let words = keys(original);
    let counted = |n: &Number| {
        words
            .get(n.word + 1)
            .filter(|w| !function(w))
            .map(|w| stem(w))
    };
    // Taken back: the stretch that holds the number is at once repeated, or
    // a word that corrects follows it and gives another number.
    let taken_back = |n: &Number| {
        repeated_at(&words, n.word)
            || (n.word + 1..words.len().min(n.word + 9)).any(|j| {
                let reach = match correction(&words, j) {
                    Some(true) => 12,
                    Some(false) if j <= n.word + 2 => 4,
                    _ => return false,
                };
                was.iter().any(|m| m.word > j && m.word <= j + reach)
            })
    };
    let again = |i: usize| {
        counted(&was[i]).is_some_and(|w| {
            was.iter()
                .enumerate()
                .any(|(j, m)| j != i && m.value == was[i].value && counted(m).as_ref() == Some(&w))
        })
    };
    // Every number in `now` matches one in `was`, in order, and each one left
    // over was taken back or said twice.
    let mut dp = vec![false; now.len() + 1];
    dp[0] = true;
    for j in 1..=now.len() {
        dp[j] = dp[j - 1] && now[j - 1].soft;
    }
    let mut hard = Vec::new();
    for (i, n) in was.iter().enumerate() {
        let gone = n.soft || taken_back(n);
        let skippable = gone || again(i);
        if !gone {
            hard.push(&n.value);
        }
        let mut next = vec![false; now.len() + 1];
        for j in 0..=now.len() {
            next[j] = skippable && dp[j]
                || j > 0 && now[j - 1].value == n.value && dp[j - 1]
                || j > 0 && now[j - 1].soft && next[j - 1];
        }
        dp = next;
    }
    dp[now.len()] && hard.iter().all(|v| now.iter().any(|n| n.value == **v))
}

/// Whether every check for the Default style passes.
pub fn accepts(said: &str, answer: &str, strength: CleanupStrength) -> bool {
    !answer.trim().is_empty() && numbers_kept(said, answer) && keeps_meaning(said, answer, strength)
}

/// Sentences and lines of a text, each with the space that follows it.
pub(super) fn sentences(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let (mut start, mut i) = (0, 0);
    while i < bytes.len() {
        let b = bytes[i];
        i += 1;
        let ends = match b {
            b'\n' => true,
            b'.' | b'?' | b'!' => {
                while i < bytes.len() && matches!(bytes[i], b'.' | b'?' | b'!' | b'"' | b')') {
                    i += 1;
                }
                if text[i..].starts_with('”') {
                    i += '”'.len_utf8();
                }
                let word = text[start..i].split_whitespace().next_back().unwrap_or("");
                bytes.get(i).is_some_and(|b| b.is_ascii_whitespace())
                    && !(b == b'.' && (super::abbreviated(word) || numbered(&text[start..i])))
            }
            _ => false,
        };
        if ends {
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            out.push(&text[start..i]);
            start = i;
        }
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

/// "2." alone at the start of a line opens a list item and ends nothing.
fn numbered(line: &str) -> bool {
    line.trim_start()
        .strip_suffix('.')
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The answer with only its faulty sentences put back as they were said.
///
/// Each sentence of the take is paired with the one that carries its points
/// on. A pair that fails the checks keeps the speaker's words, a sentence the
/// model dropped returns, and one it made up goes. The result must then pass
/// as a whole, so nothing is used on the strength of its parts alone.
pub(super) fn patched(said: &str, answer: &str, strength: CleanupStrength) -> Option<String> {
    let (was, now) = (sentences(said), sentences(answer));
    if was.len() < 2 || was.len() > 200 || now.len() > 200 {
        return None;
    }
    let of = |list: &[&str]| -> Vec<_> { list.iter().map(|s| content(&keys(s))).collect() };
    let (a, b) = (of(&was), of(&now));
    // The best partner for one sentence, where at least half its points are.
    let partner = |one: &BTreeSet<String>, all: &[BTreeSet<String>]| {
        let mut best = (0, None);
        for (j, other) in all.iter().enumerate() {
            let shared = one.iter().filter(|w| other.contains(*w)).count();
            if shared > best.0 && shared * 2 >= one.len() {
                best = (shared, Some(j));
            }
        }
        best.1
    };
    let mut links: Vec<(usize, usize)> = (0..was.len())
        .filter_map(|i| Some((i, partner(&a[i], &b)?)))
        .chain((0..now.len()).filter_map(|j| Some((partner(&b[j], &a)?, j))))
        .collect();
    links.sort_unstable();
    links.dedup();
    // Neighbouring links that share a sentence are one block.
    let mut blocks: Vec<[usize; 4]> = Vec::new();
    for (i, j) in links {
        match blocks.last_mut() {
            Some(l) if i <= l[1] || j <= l[3] => {
                if j < l[2] {
                    return None;
                }
                l[1] = l[1].max(i);
                l[3] = l[3].max(j);
            }
            _ => blocks.push([i, i, j, j]),
        }
    }
    let mut out = String::with_capacity(said.len());
    let mut add = |piece: &str| {
        if !out.is_empty() && !out.ends_with(char::is_whitespace) {
            out.push(' ');
        }
        out.push_str(piece);
    };
    let mut at = 0;
    for [from, to, first, last] in blocks {
        was[at..from].iter().for_each(|s| add(s));
        let (old, new) = (was[from..=to].concat(), now[first..=last].concat());
        let good = accepts(&old, &new, strength);
        add(if good { &new } else { &old });
        at = to + 1;
    }
    was[at..].iter().for_each(|s| add(s));
    let out = out.trim().to_owned();
    accepts(said, &out, strength).then_some(out)
}

/// The text inside whatever a model wrapped it in: a thinking block, a code
/// fence, a line that announces it, or quotation marks.
pub fn unwrapped<'a>(said: &str, answer: &'a str) -> &'a str {
    let mut text = answer.trim();
    if text.starts_with("<think>") {
        if let Some((_, rest)) = text.split_once("</think>") {
            text = rest.trim();
        }
    }
    if let Some((first, rest)) = text.split_once('\n') {
        let lead = first.trim().to_lowercase();
        if lead.ends_with(':')
            && (lead.starts_with("here is ")
                || lead.starts_with("here's ")
                || lead.starts_with("sure")
                || lead.starts_with("cleaned"))
            && !said.to_lowercase().contains(lead.trim_end_matches(':'))
        {
            text = rest.trim();
        }
    }
    if !said.contains("```") {
        if let Some(inner) = text
            .strip_prefix("```")
            .and_then(|t| t.strip_suffix("```"))
            .and_then(|t| t.split_once('\n'))
        {
            text = inner.1.trim();
        }
    }
    for (open, close) in [('"', '"'), ('“', '”')] {
        if let Some(inner) = text
            .strip_prefix(open)
            .and_then(|t| t.strip_suffix(close))
            .filter(|t| !t.contains([open, close]))
        {
            if !said.trim_start().starts_with(['"', '“']) {
                text = inner.trim();
            }
        }
    }
    text
}
