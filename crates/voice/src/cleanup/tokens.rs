//! A text as the check of a cleanup reads it: words without their marks and
//! fillers, contractions written out, and every number as its value, so that
//! "a hundred and forty nine dollars" and "$149" are the same two words.
use super::tongue::{Lexicon, Word};

pub(super) struct Token {
    /// What two words are compared by. A number is `#` and its value.
    pub key: String,
    pub word: Word,
    pub number: bool,
    /// "Third", "dritten": a number that is as often a word.
    pub ordinal: bool,
    /// "One", "eine": a number that is as often an article.
    pub one: bool,
    /// A capital that opens no sentence.
    pub cap: bool,
    /// First and last of the words between two marks.
    pub starts: bool,
    pub ends: bool,
    /// Last before a question mark.
    pub asks: bool,
    /// First word of its sentence, and that sentence's place in the text.
    pub opens: bool,
    pub sentence: usize,
    /// The mark that joins it to the word before: the period of "a.com".
    pub joined: Option<char>,
}

struct Piece {
    text: String,
    values: Vec<String>,
    cap: bool,
    starts: bool,
    ends: bool,
    asks: bool,
    opens: bool,
    sentence: usize,
    joined: Option<char>,
}

/// "Don't" as "do not". What follows an apostrophe that only shows
/// belonging, or an "is" that may be left out, goes.
fn contraction(word: &str) -> Option<Vec<&str>> {
    let (base, tail) = word.rsplit_once('\'')?;
    Some(match (base, tail) {
        ("won", "t") => vec!["will", "not"],
        ("can", "t") => vec!["can", "not"],
        ("shan", "t") => vec!["shall", "not"],
        ("ain", "t") => vec!["is", "not"],
        ("let", "s") => vec!["let", "us"],
        (_, "t") => vec![base.strip_suffix('n')?, "not"],
        (_, "ll") => vec![base, "will"],
        (_, "re") => vec![base, "are"],
        (_, "ve") => vec![base, "have"],
        (_, "m") => vec![base, "am"],
        (_, "d") => vec![base, "would"],
        (_, "s") => vec![base],
        _ => return None,
    })
}

fn pieces(text: &str, lexicon: &Lexicon) -> Vec<Piece> {
    let tongue = lexicon.tongue;
    let chars: Vec<char> = text.chars().collect();
    let at = |i: usize| chars.get(i).copied().unwrap_or(' ');
    let mut out: Vec<Piece> = Vec::with_capacity(chars.len() / 5);
    let (mut i, mut sentence) = (0, 0);
    let (mut starts, mut opens, mut line) = (true, true, true);
    let mut joined = None;
    let mut tight = false;
    while i < chars.len() {
        let c = chars[i];
        if c == '\n' {
            if let Some(last) = out.last_mut() {
                last.ends = true;
            }
            (starts, opens, line, tight, joined) = (true, true, true, false, None);
            sentence += 1;
            i += 1;
            continue;
        }
        if c.is_whitespace() {
            (tight, joined) = (false, None);
            i += 1;
            continue;
        }
        if c.is_ascii_digit() {
            let from = i;
            let mut groups: Vec<(char, String)> = Vec::new();
            loop {
                let mut group = String::new();
                while at(i).is_ascii_digit() {
                    group.push(at(i));
                    i += 1;
                }
                groups.push((
                    if groups.is_empty() {
                        ' '
                    } else {
                        at(i - group.len() - 1)
                    },
                    group,
                ));
                if matches!(at(i), '.' | ',' | ':' | '\'' | '’') && at(i + 1).is_ascii_digit() {
                    i += 1;
                } else {
                    break;
                }
            }
            // The mark that opens a list item is no number.
            if std::mem::take(&mut line)
                && groups.len() == 1
                && matches!(at(i), '.' | ')')
                && at(i + 1).is_whitespace()
                && chars[i + 1..]
                    .iter()
                    .take_while(|c| **c != '\n')
                    .any(|c| c.is_alphanumeric())
            {
                i += 1;
                continue;
            }
            if groups.len() == 2 && groups[1].0 == ':' && groups[1].1 == "00" {
                groups.pop();
            }
            let minus = from > 0
                && matches!(chars[from - 1], '-' | '−')
                && (from == 1 || chars[from - 2].is_whitespace());
            let mut values: Vec<String> = Vec::new();
            let mut whole = groups[0].1.len() <= 3;
            for (mark, group) in groups {
                match values.last_mut() {
                    // 1,250 is one number.
                    Some(v)
                        if whole
                            && group.len() == 3
                            && (mark == tongue.group || matches!(mark, '\'' | '’')) =>
                    {
                        v.push_str(&group)
                    }
                    Some(_) => {
                        whole = false;
                        values.push(group)
                    }
                    None => values.push(if minus { format!("-{group}") } else { group }),
                }
            }
            // "1 250" in a language that groups with a space.
            let before = chars[..from.saturating_sub(1)]
                .iter()
                .rev()
                .take_while(|c| c.is_ascii_digit())
                .count();
            if let Some(last) = out.last_mut().filter(|l| {
                tongue.spaced
                    && !tight
                    && (1..=3).contains(&before)
                    && !l.ends
                    && l.values.len() == 1
                    && values.len() == 1
                    && values[0].len() == 3
            }) {
                last.values[0].push_str(&values[0]);
            } else {
                out.push(Piece {
                    text: String::new(),
                    values,
                    cap: false,
                    starts,
                    ends: false,
                    asks: false,
                    opens,
                    sentence,
                    joined: joined.take(),
                });
            }
            (starts, opens, tight, joined) = (false, false, true, None);
            continue;
        }
        line = line && !c.is_alphanumeric();
        if c.is_alphanumeric() || c == '\'' && !tight && at(i + 1).is_alphabetic() {
            let from = i;
            while at(i).is_alphanumeric() && !at(i).is_ascii_digit()
                || i == from
                || matches!(at(i), '\'' | '’') && at(i + 1).is_alphabetic()
            {
                i += 1;
            }
            // "P.m." and "e.g." are one word.
            let mut raw: String = chars[from..i].iter().collect();
            while i - from <= 9
                && at(i) == '.'
                && raw.chars().count() <= 5
                && at(i - 1).is_alphabetic()
                && (i - from == 1 || at(i.wrapping_sub(2)) == '.')
                && at(i + 1).is_alphabetic()
                && !at(i + 2).is_alphanumeric()
            {
                raw.push(at(i + 1));
                i += 2;
            }
            if raw == "R" && at(i) == '$' {
                raw.push('$');
                i += 1;
            }
            let lower = raw.to_lowercase().replace('’', "'");
            // The "st" of "1st" and the "er" of "1er".
            if tight
                && joined.is_none()
                && out.last().is_some_and(|p| !p.values.is_empty())
                && matches!(
                    lower.as_str(),
                    "st" | "nd"
                        | "rd"
                        | "th"
                        | "er"
                        | "ère"
                        | "re"
                        | "e"
                        | "ème"
                        | "de"
                        | "ste"
                        | "º"
                        | "ª"
                        | "o"
                        | "a"
                )
            {
                continue;
            }
            let first = raw.trim_start_matches('\'');
            let cap = first.starts_with(char::is_uppercase)
                && (!opens || first.chars().skip(1).any(char::is_uppercase))
                && !(tongue.code == "en" && (lower == "i" || lower.starts_with("i'")));
            if lexicon.filler(&lower) {
                // Its marks stay with the word before it.
                tight = true;
                continue;
            }
            let bare = lower.trim_start_matches('\'');
            let words: Vec<&str> = if let Some(long) = lexicon.alias(&lower).or(lexicon.alias(bare))
            {
                long.split(' ').collect()
            } else if let Some(words) = (tongue.code == "en").then(|| contraction(bare)).flatten() {
                words
            } else if tongue.elides {
                bare.split('\'')
                    .flat_map(|w| {
                        lexicon
                            .alias(w)
                            .map_or_else(|| vec![w], |a| a.split(' ').collect())
                    })
                    .collect()
            } else {
                vec![bare]
            };
            for (n, word) in words.into_iter().filter(|w| !w.is_empty()).enumerate() {
                out.push(Piece {
                    text: word.to_owned(),
                    values: Vec::new(),
                    cap: cap && n == 0,
                    starts,
                    ends: false,
                    asks: false,
                    opens,
                    sentence,
                    joined: joined.take(),
                });
                (starts, opens) = (false, false);
            }
            tight = true;
            continue;
        }
        i += 1;
        if matches!(c, '$' | '€' | '£' | '%') {
            out.push(Piece {
                text: c.to_string(),
                values: Vec::new(),
                cap: false,
                starts,
                ends: false,
                asks: false,
                opens,
                sentence,
                joined: None,
            });
            (starts, opens, tight) = (false, false, true);
            continue;
        }
        // Between two letters a mark joins, and before a space it parts.
        if tight && at(i).is_alphanumeric() {
            joined = Some(c);
            continue;
        }
        let parts = match c {
            ',' | ';' | ':' | '—' | '–' | '…' | '.' | '?' | '!' => true,
            '-' => !tight && at(i).is_whitespace(),
            _ => false,
        };
        let last_word = out.last().map_or("", |p| p.text.as_str());
        if parts && !(c == '.' && super::abbreviated(&format!("{last_word}."))) {
            if let Some(last) = out.last_mut() {
                last.ends = true;
                last.asks |= c == '?';
            }
            starts = true;
            if matches!(c, '.' | '?' | '!') && !opens {
                opens = true;
                sentence += 1;
            }
        }
    }
    // "$149" is said "149 dollars".
    for i in 1..out.len() {
        if matches!(out[i - 1].text.as_str(), "$" | "€" | "£" | "r$") && !out[i].values.is_empty()
        {
            let (a, b) = out.split_at_mut(i);
            let (sign, number) = (&mut a[i - 1], &mut b[0]);
            std::mem::swap(&mut sign.text, &mut number.text);
            std::mem::swap(&mut sign.values, &mut number.values);
        }
    }
    phrased(out, lexicon)
}

/// Spoken forms of several words: "per cent".
fn phrased(mut out: Vec<Piece>, lexicon: &Lexicon) -> Vec<Piece> {
    for (from, to) in &lexicon.phrases {
        let mut i = 0;
        while i + from.len() <= out.len() {
            let fits = (0..from.len())
                .all(|n| out[i + n].text == from[n] && (n + 1 == from.len() || !out[i + n].ends));
            if !fits || i > 0 && out[i - 1].text == to[0] {
                i += 1;
                continue;
            }
            let last = &out[i + from.len() - 1];
            let (ends, asks) = (last.ends, last.asks);
            let first = out[i].starts;
            let (opens, sentence) = (out[i].opens, out[i].sentence);
            let new = to.iter().enumerate().map(|(n, w)| Piece {
                text: (*w).to_owned(),
                values: Vec::new(),
                cap: false,
                starts: first && n == 0,
                ends: ends && n + 1 == to.len(),
                asks: asks && n + 1 == to.len(),
                opens: opens && n == 0,
                sentence,
                joined: None,
            });
            let new: Vec<_> = new.collect();
            i += new.len();
            let at = i - new.len();
            out.splice(at..at + from.len(), new);
        }
    }
    out
}

/// The values of a run of number words: "twenty five" is 25, "three thirty"
/// is 3 and 30 as in 3:30, and "twenty twenty six" is 2026.
fn run_values(run: &[(u64, bool)], french: bool) -> Vec<String> {
    let mut values: Vec<u64> = Vec::new();
    let mut open: Option<u64> = None;
    // What the next word must stay under to belong to the value before it.
    let under = |v: u64| match v % 100 {
        0 if v == 0 => 0,
        0 if v.is_multiple_of(1000) => 1000,
        0 => 100,
        60 | 80 if french => 20,
        t if t >= 20 && t % 10 == 0 => 10,
        _ => 0,
    };
    for &(n, scale) in run {
        open = Some(match (open, scale) {
            (Some(v), true) => {
                let part = v % (n * 10);
                match (n, part) {
                    // "Two thousand five hundred": only the last part is scaled.
                    (100, 0) => v + 100,
                    (100, p) if p < 100 => v - p + p * 100,
                    (1000, _) if v >= 1_000_000 => {
                        let p = v % 1_000_000;
                        v - p + p.max(1) * 1000
                    }
                    _ => v.saturating_mul(n),
                }
            }
            (None, true) => n,
            // Quatre-vingt, and the ten of soixante-dix-sept.
            (Some(4), false) if french && n == 20 => 80,
            (Some(v), false) if french && v % 20 == 10 && (7..10).contains(&n) => v + n,
            (Some(v), false) if n > 0 && n < under(v) => v + n,
            (other, false) => {
                values.extend(other);
                n
            }
        });
    }
    values.extend(open);
    if values.len() == 2 && (18..=21).contains(&values[0]) && (10..100).contains(&values[1]) {
        return vec![format!("{}{}", values[0], values[1])];
    }
    if values.len() >= 3 && values.iter().all(|v| *v < 10) {
        return vec![values.iter().map(u64::to_string).collect()];
    }
    values.iter().map(u64::to_string).collect()
}

/// The text's words, in order.
pub(super) fn tokens(text: &str, lexicon: &Lexicon) -> Vec<Token> {
    let list = pieces(text, lexicon);
    let tongue = lexicon.tongue;
    let (english, french) = (tongue.code == "en", tongue.code == "fr");
    let mut out: Vec<Token> = Vec::with_capacity(list.len());
    let word = |i: usize| list.get(i).map_or("", |p| p.text.as_str());
    let digits = |i: usize| list.get(i).is_some_and(|p| !p.values.is_empty());
    let number = |i: usize| {
        lexicon
            .number(word(i))
            .or_else(|| (english && matches!(word(i), "oh" | "o")).then_some((0, false)))
    };
    let begins = |i: usize| digits(i) || lexicon.number(word(i)).is_some();
    let fits = |i: usize, words: &[&str]| {
        words
            .iter()
            .enumerate()
            .all(|(n, w)| word(i + n) == *w && (n + 1 == words.len() || !list[i + n].ends))
    };
    let add = |out: &mut Vec<Token>, key: String, from: usize, to: usize, ordinal: bool| {
        let (a, b) = (&list[from], &list[to]);
        out.push(Token {
            number: key.starts_with('#'),
            word: Word::default(),
            key,
            ordinal,
            one: false,
            cap: false,
            starts: a.starts,
            ends: b.ends,
            asks: b.asks,
            opens: a.opens,
            sentence: a.sentence,
            joined: a.joined,
        })
    };
    // The minutes that "half past" and "y media" stand for.
    let clock = |hour: u64, minutes: i64| {
        if minutes < 0 {
            (if hour <= 1 { 12 } else { hour - 1 }, 60 + minutes)
        } else {
            (hour, minutes)
        }
    };
    let mut i = 0;
    let mut decimal = false;
    while i < list.len() {
        // Minutes relative to an hour. A range ("five to ten people")
        // is not a clock time without a time cue.
        if english {
            let integer = |j: usize| {
                list.get(j)?
                    .values
                    .first()
                    .and_then(|v| v.parse::<u64>().ok())
                    .or_else(|| number(j).map(|v| v.0))
                    .or_else(|| lexicon.one(word(j)).then_some(1))
            };
            let side = i + 1 + usize::from(matches!(word(i + 1), "minute" | "minutes"));
            if let (Some(m), Some(h)) = (integer(i), integer(side + 1)) {
                let near = i.saturating_sub(3)..i;
                let clock_cue = side > i + 1
                    || near.into_iter().any(|j| {
                        matches!(
                            word(j),
                            "at" | "by"
                                | "around"
                                | "before"
                                | "until"
                                | "after"
                                | "about"
                                | "is"
                                | "was"
                        )
                    });
                if (1..=59).contains(&m)
                    && (1..=24).contains(&h)
                    && (word(side) == "past" || word(side) == "to" && clock_cue)
                    && !matches!(
                        word(side + 2),
                        "minutes" | "minute" | "min" | "hours" | "hour" | "h"
                    )
                    && !list[i..=side].iter().any(|p| p.ends)
                {
                    let (hour, minutes) = clock(
                        h,
                        if word(side) == "past" {
                            m as i64
                        } else {
                            -(m as i64)
                        },
                    );
                    add(&mut out, format!("#{hour}"), i, i, false);
                    add(&mut out, format!("#{minutes}"), side + 1, side + 1, false);
                    i = side + 2;
                    continue;
                }
            }
        }
        let before = lexicon.before.iter().find_map(|(words, minutes)| {
            let at = i + words.len();
            if !fits(i, words) || list[at - 1].ends {
                return None;
            }
            let hour = if digits(at) {
                list[at].values.first()?.parse().ok()?
            } else {
                lexicon
                    .number(word(at))
                    .map(|n| n.0)
                    .or_else(|| lexicon.ordinal(word(at)))?
            };
            (hour <= 24).then(|| (at, clock(hour, *minutes)))
        });
        if let Some((at, (hour, minutes))) = before {
            add(&mut out, format!("#{hour}"), i, i, false);
            add(&mut out, format!("#{minutes}"), at, at, false);
            i = at + 1;
            continue;
        }
        // "Two point five", and never "the point is".
        if lexicon.point(word(i))
            && out.last().is_some_and(|t| t.number && !t.ends)
            && !list[i].ends
            && (digits(i + 1) || number(i + 1).is_some())
        {
            decimal = true;
            i += 1;
            continue;
        }
        let from = i;
        let mut last_ordinal = false;
        let mut values = if digits(i) {
            let mut values = list[i].values.clone();
            i += 1;
            // "5 million".
            if let Some((scale, true)) = lexicon.number(word(i)).filter(|_| !list[i - 1].ends) {
                if let Some(v) = values.last().and_then(|v| v.parse::<u64>().ok()) {
                    *values.last_mut().unwrap() = v.saturating_mul(scale).to_string();
                    i += 1;
                }
            }
            values
        } else {
            let mut run: Vec<(u64, bool)> = Vec::new();
            let one = lexicon.one(word(i));
            // "One" alone is as often a pronoun, and "eine" an article.
            let counts = !one
                || !list[i].ends
                    && (begins(i + 1)
                        || english && fits(i + 1, &["and", "a", "half"])
                        || lexicon.point(word(i + 1))
                            && (digits(i + 2) || number(i + 2).is_some()));
            while counts && i < list.len() {
                let zero = decimal || !run.is_empty() && run.iter().all(|(v, _)| *v < 10);
                let found = if one && run.is_empty() {
                    Some((1, false))
                } else if zero {
                    number(i)
                } else {
                    lexicon.number(word(i))
                };
                let open = run.last().map_or(0, |(v, _)| *v);
                if let Some(n) = found {
                    run.push(n);
                } else if !run.is_empty()
                    && lexicon.joiner(word(i))
                    && if english { open >= 100 } else { open >= 10 }
                    && lexicon
                        .number(word(i + 1))
                        .is_some_and(|(n, scale)| !scale && n > 0 && n < open)
                {
                    // "A hundred and forty nine", "treinta y cinco".
                } else {
                    // "Twenty first".
                    if let Some(v) = lexicon
                        .ordinal(word(i))
                        .filter(|v| *v < 10 && open >= 20 && open.is_multiple_of(10))
                    {
                        run.push((v, false));
                        last_ordinal = true;
                        i += 1;
                    }
                    break;
                }
                i += 1;
                if list[i - 1].ends {
                    break;
                }
            }
            let spelled = decimal && run.len() > 1 && run.iter().all(|(v, _)| *v < 10);
            if spelled {
                vec![run.iter().map(|(v, _)| v.to_string()).collect()]
            } else {
                run_values(&run, french)
            }
        };
        decimal = false;
        if !values.is_empty() {
            if english && values.len() == 1 && !list[i - 1].ends && fits(i, &["and", "a", "half"]) {
                // Decimals are two tokens, just as for "two point five".
                values.push("5".into());
                i += 3;
            }
            let after = lexicon.after.iter().find_map(|(words, minutes)| {
                (values.len() == 1 && !list[i - 1].ends && fits(i, words))
                    .then_some((words, *minutes))
            });
            if let Some((words, minutes)) = after {
                let hour = values[0].parse().unwrap_or(0);
                let (hour, minutes) = clock(hour, minutes);
                values = vec![hour.to_string(), minutes.to_string()];
                i += words.len();
            }
            let to = i - 1;
            for (n, value) in values.iter().enumerate() {
                add(&mut out, format!("#{value}"), from, to, last_ordinal);
                let token = out.last_mut().unwrap();
                token.starts &= n == 0;
                token.opens &= n == 0;
                token.ends &= n + 1 == values.len();
            }
            continue;
        }
        let piece = &list[i];
        if let Some(value) = lexicon.ordinal(&piece.text) {
            add(&mut out, format!("#{value}"), i, i, true);
            i += 1;
            continue;
        }
        add(&mut out, piece.text.clone(), i, i, false);
        let token = out.last_mut().unwrap();
        token.word = lexicon.word(&piece.text);
        token.one = lexicon.one(&piece.text);
        token.cap = piece.cap;
        i += 1;
    }
    settle(&mut out, lexicon);
    out
}

/// What a word is can depend on the words around it.
fn settle(list: &mut [Token], lexicon: &Lexicon) {
    let english = lexicon.tongue.code == "en";
    for i in 0..list.len() {
        let me = i > 0 && list[i - 1].word.person == Some(0);
        let t = &mut list[i];
        let own = match t.word.kind {
            // "I think" is doubt, and "think about it" is not.
            Some("think") if english => !me,
            // The month, and the man.
            Some("maybe") if t.key == "may" => t.cap,
            Some("will") => t.cap,
            // ", no," answers or takes back. It turns nothing.
            Some("not") => {
                t.starts
                    && t.ends
                    && lexicon
                        .cues
                        .iter()
                        .any(|(words, _)| words[..] == [&t.key[..]])
            }
            _ => false,
        };
        if own {
            t.word.kind = None;
        }
    }
}
