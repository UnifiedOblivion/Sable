//! Lay out a list that was spoken as one. Three items or more, each opened
//! by its own mark in order, or it stays a sentence.
use super::{speech::key_slice, strip_edge_punct};

/// One spoken mark: the words it takes, and the place it claims.
struct Mark {
    at: usize,
    len: usize,
    place: usize,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    /// "First ... second ... third ..."
    Order,
    /// "One, ... Two, ... Three, ..."
    Count,
    /// "Number one ... number two ..." and "step one ... step two ..."
    Number,
    Bullet,
}

const COUNTS: [&str; 10] = [
    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
];
const ORDERS: [&str; 10] = [
    "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth",
];

fn is(word: &str, expected: &str) -> bool {
    key_slice(word).eq_ignore_ascii_case(expected)
}

fn closes(word: &str) -> bool {
    word.ends_with(['.', ',', ':', ';', '?', '!', '—', '–'])
}

fn mark(words: &[&str], i: usize, style: Style) -> Option<Mark> {
    let word = strip_edge_punct(words[i]);
    let before = i.checked_sub(1).map(|j| words[j]);
    let next = words.get(i + 1).copied().unwrap_or("");
    let joined = |j: usize| matches!(strip_edge_punct(words[j]), "and" | "then" | "And" | "Then");
    // A mark opens a clause: at the start, after a stop, or after "and".
    let opens = before.is_none_or(closes) || i > 1 && joined(i - 1) && closes(words[i - 2]);
    let phrase = !opens && before.is_some_and(held);
    let (len, place) = match style {
        Style::Order => {
            let place = ORDERS
                .iter()
                .position(|o| {
                    word.eq_ignore_ascii_case(o)
                        || word.len() == o.len() + 2
                            && word.to_ascii_lowercase().strip_suffix("ly") == Some(o)
                })
                .map(|p| p + 1)
                .or_else(|| {
                    ["finally", "lastly"]
                        .iter()
                        .any(|l| word.eq_ignore_ascii_case(l))
                        .then_some(0)
                })?;
            // "First of all", "the first time", "she came second".
            if ["of", "time", "place", "half", "class", "aid", "name", "one"]
                .iter()
                .any(|n| is(next, n))
                || phrase
                || !opens && place == 0
            {
                return None;
            }
            (1, place)
        }
        Style::Count => {
            let digits = words[i].strip_suffix(['.', ')', ':']).unwrap_or("");
            let place = COUNTS
                .iter()
                .position(|c| word.eq_ignore_ascii_case(c))
                .map(|p| p + 1)
                .filter(|_| words[i].ends_with([',', '.', ':']))
                .or_else(|| digits.parse().ok().filter(|p| (1..=20).contains(p)))?;
            if !opens {
                return None;
            }
            (1, place)
        }
        Style::Number => {
            if !(word.eq_ignore_ascii_case("number") || word.eq_ignore_ascii_case("step")) || phrase
            {
                return None;
            }
            let count = strip_edge_punct(next);
            let place = COUNTS
                .iter()
                .position(|c| count.eq_ignore_ascii_case(c))
                .map(|p| p + 1)
                .or_else(|| count.parse().ok().filter(|p| (1..=20).contains(p)))?;
            (2, place)
        }
        Style::Bullet => {
            if !word.eq_ignore_ascii_case("bullet") || phrase {
                return None;
            }
            let point = is(next, "point");
            // "Bullet trains" and "bullet journal" name things.
            if !point && !words[i].ends_with([',', ':', '.']) {
                return None;
            }
            (1 + usize::from(point), 0)
        }
    };
    Some(Mark { at: i, len, place })
}

/// A word that makes the next one part of a phrase: "the first", "my second",
/// "came third", "at one".
fn held(word: &str) -> bool {
    matches!(
        key_slice(word).to_ascii_lowercase().as_str(),
        "the"
            | "a"
            | "an"
            | "my"
            | "our"
            | "your"
            | "his"
            | "her"
            | "its"
            | "their"
            | "this"
            | "that"
            | "every"
            | "each"
            | "one"
            | "per"
            | "at"
            | "in"
            | "on"
            | "from"
            | "of"
            | "for"
            | "to"
            | "by"
            | "is"
            | "was"
            | "be"
            | "came"
            | "come"
            | "comes"
            | "finished"
            | "placed"
            | "ranked"
            | "got"
            | "last"
            | "next"
            | "very"
            | "phone"
            | "twenty"
            | "thirty"
            | "forty"
            | "fifty"
            | "april"
            | "may"
            | "june"
            | "july"
            | "march"
            | "august"
            | "january"
            | "february"
            | "september"
            | "october"
            | "november"
            | "december"
    )
}

fn marks(words: &[&str], style: Style) -> Option<Vec<Mark>> {
    let mut found: Vec<Mark> = Vec::new();
    for i in 0..words.len() {
        let Some(mark) = mark(words, i, style) else {
            continue;
        };
        if style != Style::Bullet {
            let next = found.len() + 1;
            // "Finally" closes a list that was already counted.
            if mark.place == 0 && (found.len() < 2 || found.last().is_some_and(|m| m.place == 0)) {
                continue;
            }
            if mark.place != 0 && mark.place != next {
                // Out of order: this is no list.
                if found.is_empty() {
                    continue;
                }
                return None;
            }
        }
        found.push(mark);
    }
    let enough = if style == Style::Bullet { 2 } else { 3 };
    (found.len() >= enough).then_some(found)
}

fn capital(item: &str) -> String {
    let mut chars = item.chars();
    let technical = item.split(' ').next().is_some_and(|w| {
        w.contains(['_', '/', '\\', '.']) || w.chars().skip(1).any(char::is_uppercase)
    });
    match chars.next() {
        Some(c) if !technical => c.to_uppercase().chain(chars).collect(),
        _ => item.into(),
    }
}

/// The line with its spoken list laid out, or `None` where it holds none.
pub(super) fn lay_out(line: &str) -> Option<String> {
    let has = |word: &str| {
        line.as_bytes()
            .windows(word.len())
            .any(|w| w.eq_ignore_ascii_case(word.as_bytes()))
    };
    let styles = [
        (Style::Order, has("third")),
        (
            Style::Number,
            ["number three", "number 3", "step three", "step 3"]
                .into_iter()
                .any(has),
        ),
        (Style::Count, has("three") || line.contains('3')),
        (Style::Bullet, has("bullet")),
    ];
    if !styles.iter().any(|s| s.1) {
        return None;
    }
    let words: Vec<_> = line.split_whitespace().collect();
    let (style, marks) = styles
        .iter()
        .filter(|s| s.1)
        .find_map(|&(s, _)| Some((s, marks(&words, s)?)))?;
    let mut items = Vec::with_capacity(marks.len());
    let mut rest = String::new();
    for (n, m) in marks.iter().enumerate() {
        let mut from = m.at + m.len;
        let mut to = marks.get(n + 1).map_or(words.len(), |next| next.at);
        while from < to && matches!(strip_edge_punct(words[from]), "" | "is" | "then") {
            from += 1;
        }
        if n + 1 == marks.len() {
            // What follows the last item's sentence is no part of the list.
            if let Some(stop) = (from..to).find(|&j| words[j].ends_with(['.', '?', '!'])) {
                rest = words[stop + 1..to].join(" ");
                to = stop + 1;
            }
        } else {
            while to > from && matches!(strip_edge_punct(words[to - 1]), "and" | "then" | "And") {
                to -= 1;
            }
        }
        let item = words[from..to].join(" ");
        let one = !item
            .trim_end_matches(['.', ',', ';'])
            .contains(['.', '?', '!']);
        let item = if one {
            item.trim_end_matches(['.', ',', ';', ':'])
        } else {
            item.trim_end_matches([',', ';', ':'])
        };
        if !item.contains(char::is_alphabetic) {
            return None;
        }
        items.push(capital(item));
    }
    // "First graders, second graders and third graders" and "first floor
    // lobby, second floor kitchen" count things and list no steps.
    let bare = |m: &Mark| !words[m.at].ends_with([',', '.', ':']);
    if style == Style::Order && marks.iter().all(bare) {
        let open = |item: &String| item.split(' ').next().unwrap_or("").to_lowercase();
        if items.iter().any(|i| !i.contains(' '))
            || items.iter().all(|i| open(i) == open(&items[0]))
        {
            return None;
        }
    }
    let lead = &words[..marks[0].at];
    let mut out = String::with_capacity(line.len() + 8);
    if !lead.is_empty() {
        let lead = lead.join(" ");
        let short = lead.split(' ').count() <= 8 && !lead.trim_end_matches('.').contains('.');
        if lead.ends_with(['?', '!', ':']) || lead.ends_with('.') && !short {
            out.push_str(&lead);
        } else {
            out.push_str(lead.trim_end_matches([',', '.', ';', ' ']));
            out.push(':');
        }
        out.push('\n');
    }
    for (n, item) in items.iter().enumerate() {
        if n > 0 {
            out.push('\n');
        }
        if style == Style::Bullet {
            out.push_str("• ");
        } else {
            out.push_str(&(n + 1).to_string());
            out.push_str(". ");
        }
        out.push_str(item);
    }
    if !rest.is_empty() {
        out.push('\n');
        out.push_str(&rest);
    }
    Some(out)
}

/// The mark that opens a laid-out item, and the item.
pub(super) fn item(line: &str) -> Option<(&str, &str)> {
    if let Some(rest) = line.strip_prefix("• ") {
        return Some((&line[..line.len() - rest.len()], rest));
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let rest = line[digits..].strip_prefix(". ")?;
    (1..=2)
        .contains(&digits)
        .then(|| (&line[..line.len() - rest.len()], rest))
}
