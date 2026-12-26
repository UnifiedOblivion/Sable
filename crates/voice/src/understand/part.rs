//! A stretch of what was said, as words to compare and as the text it was.

/// One word. `from` and `to` are its place in the text, without the sign of
/// the sentence behind it.
#[derive(Clone, Debug, PartialEq)]
pub struct Word {
    pub key: String,
    from: usize,
    to: usize,
    /// Its number in the text, to tell whether two stood side by side.
    at: usize,
    /// A comma or a full stop follows.
    cut: bool,
    /// The quotation it stands in, counted from one.
    quote: Option<usize>,
}
impl Word {
    /// "Discord's" as the name it is made of.
    pub fn owner(&self, text: &str) -> Self {
        let shown = &text[self.from..self.to];
        let short = shown.strip_suffix("'s").or(shown.strip_suffix("’s"));
        match (self.key.strip_suffix("'s"), short) {
            (Some(key), Some(short)) => Self {
                key: key.to_owned(),
                to: self.from + short.len(),
                ..self.clone()
            },
            _ => self.clone(),
        }
    }
}
/// Sounds between words.
const NOISE: &[&str] = &["um", "uh", "uhm", "erm", "er", "hmm", "mm"];

/// The quotations in a text, from one mark to the other. One that nobody
/// closed goes to the end. An apostrophe opens one only before a word, and
/// only where another one closes it behind a word.
fn quotations(text: &str) -> Vec<(usize, usize)> {
    let mut all = vec![];
    let mut from = 0;
    while let Some((at, mark)) = text[from..].char_indices().find(|(at, c)| {
        let before = text[..from + at].chars().next_back();
        match c {
            // 27" is a size.
            '"' => !before.is_some_and(|b| b.is_ascii_digit()),
            '\'' | '‘' | '`' => before.is_none_or(|b| b.is_whitespace() || b == '('),
            _ => "“”„«»‹›「『《".contains(*c),
        }
    }) {
        let start = from + at;
        let inside = start + mark.len_utf8();
        let closes = |c: char| match mark {
            '\'' | '‘' => matches!(c, '\'' | '’'),
            '“' | '”' | '„' => matches!(c, '“' | '”' | '"'),
            '«' | '»' => matches!(c, '«' | '»'),
            '‹' | '›' => matches!(c, '‹' | '›'),
            '「' => c == '」',
            '『' => c == '』',
            '《' => c == '》',
            _ => c == mark,
        };
        let single = matches!(mark, '\'' | '‘');
        let end = text[inside..].char_indices().find(|(at, c)| {
            let next = text[inside + at + c.len_utf8()..].chars().next();
            closes(*c) && (!single || next.is_none_or(|n| !n.is_alphanumeric()))
        });
        match end {
            Some((at, c)) => {
                from = inside + at + c.len_utf8();
                all.push((start, from))
            }
            None if single => from = inside,
            None => {
                all.push((start, text.len()));
                break;
            }
        }
    }
    all
}

pub fn tokens(text: &str) -> Vec<Word> {
    let quotes = quotations(text);
    let mut words: Vec<Word> = vec![];
    for (at, part) in text.split_whitespace().enumerate() {
        let from = part.as_ptr() as usize - text.as_ptr() as usize;
        let shown = part.trim_end_matches(['.', ',', '!', '?', ':', '…']);
        let key = shown
            .trim_matches(|c: char| !c.is_alphanumeric() && c != '%')
            .to_lowercase()
            .replace('’', "'");
        let key = match (key.as_str(), shown) {
            ("", "&" | "+") => "and".to_owned(),
            _ => key,
        };
        let noise = NOISE.contains(&key.as_str());
        if key.is_empty() || noise {
            if let Some(last) = words.last_mut() {
                last.cut |= !noise
            }
            continue;
        }
        let to = from + shown.len();
        let quote = quotes.iter().position(|q| q.0 < to && from < q.1);
        words.push(Word {
            key,
            from,
            to,
            at,
            cut: shown.len() < part.len(),
            quote: quote.map(|n| n + 1),
        })
    }
    words
}

#[derive(Clone, Copy, Debug)]
pub struct Part<'a> {
    pub text: &'a str,
    pub words: &'a [Word],
}
fn starts(words: &[Word], phrase: &str) -> Option<usize> {
    let mut n = 0;
    for word in phrase.split(' ') {
        if words.get(n)?.key != word {
            return None;
        }
        n += 1
    }
    Some(n)
}
impl<'a> Part<'a> {
    pub fn new(text: &'a str, words: &'a [Word]) -> Self {
        Self { text, words }
    }
    fn with(self, words: &'a [Word]) -> Self {
        Self { words, ..self }
    }
    pub fn from(self, at: usize) -> Self {
        self.with(&self.words[at..])
    }
    pub fn to(self, at: usize) -> Self {
        self.with(&self.words[..at])
    }
    /// Two parts, where both have a word in them.
    pub fn split_at(self, at: usize) -> Option<(Self, Self)> {
        (at > 0 && at < self.words.len()).then(|| (self.to(at), self.from(at)))
    }
    /// The whole of it is one of these.
    pub fn is(self, phrases: &[&str]) -> bool {
        phrases
            .iter()
            .any(|p| starts(self.words, p) == Some(self.words.len()))
    }
    /// What follows the first of these that it begins with. Never nothing.
    pub fn after(self, phrases: &[&str]) -> Option<Self> {
        let n = phrases
            .iter()
            .find_map(|p| starts(self.words, p).filter(|n| *n < self.words.len()))?;
        Some(self.from(n))
    }
    /// What stands before the first of these that it ends with. Never nothing.
    pub fn before(self, phrases: &[&str]) -> Option<Self> {
        let all = self.words.len();
        phrases.iter().find_map(|p| {
            let n = p.split(' ').count();
            let at = all.checked_sub(n).filter(|at| *at > 0)?;
            starts(&self.words[at..], p).map(|_| self.to(at))
        })
    }
    fn link(self, at: usize, links: &[&str]) -> Option<(Self, Self)> {
        let link = |l: &&str| starts(&self.words[at..], l);
        let n = links.iter().filter_map(link).max()?;
        (at > 0 && at + n < self.words.len()).then(|| (self.to(at), self.from(at + n)))
    }
    /// The two sides of the last of these words.
    pub fn parted(self, links: &[&str]) -> Option<(Self, Self)> {
        (1..self.words.len())
            .rev()
            .find_map(|at| self.link(at, links))
    }
    /// The two sides of the first of them.
    pub fn parted_first(self, links: &[&str]) -> Option<(Self, Self)> {
        (1..self.words.len()).find_map(|at| self.link(at, links))
    }
    pub fn last_of(self, word: &str) -> Option<usize> {
        self.words.iter().rposition(|w| w.key == word)
    }
    /// Whether one of these words is in it.
    pub fn has(self, words: &[&str]) -> bool {
        self.words.iter().any(|w| words.contains(&w.key.as_str()))
    }
    /// Whether it is written as a name is: each word with a large letter, but
    /// for the small ones between.
    pub fn named(self) -> bool {
        let large = |w: &Word| {
            let first = self.text[w.from..w.to]
                .chars()
                .find(|c| c.is_alphanumeric());
            first.is_some_and(|c| c.is_uppercase() || c.is_ascii_digit())
        };
        let small = |w: &Word| matches!(w.key.as_str(), "of" | "the" | "and" | "de" | "la" | "von");
        self.words.first().is_some_and(large) && self.words.iter().all(|w| large(w) || small(w))
    }
    pub fn cut_after(self, n: usize) -> bool {
        n > 0 && self.words.get(n - 1).is_some_and(|w| w.cut)
    }
    /// Whether it begins inside of a quotation, and so with no order.
    pub fn quoted(self) -> bool {
        self.words.first().is_some_and(|w| w.quote.is_some())
    }
    /// Whether two words stand in the same quotation: nothing ends and
    /// nothing begins between them.
    pub fn together(self, a: usize, b: usize) -> bool {
        let quote = |n: usize| self.words.get(n).and_then(|w| w.quote);
        quote(a).is_some() && quote(a) == quote(b)
    }
    /// The sentence at its commas, full stops and every "and", each part with
    /// the word it begins at.
    pub fn parts(self) -> Vec<(usize, Self)> {
        let mut parts = vec![];
        let mut from = 0;
        for (i, word) in self.words.iter().enumerate() {
            let joins = matches!(word.key.as_str(), "and" | "then" | "plus" | "afterwards");
            if (joins || word.cut) && !self.together(i, i + 1) {
                let to = if joins { i } else { i + 1 };
                if to > from {
                    parts.push((from, self.with(&self.words[from..to])))
                }
                from = i + 1
            }
        }
        if from < self.words.len() {
            parts.push((from, self.from(from)))
        }
        parts
    }
    /// The words as they are compared, with a space between them.
    pub fn keys(self) -> String {
        let keys: Vec<&str> = self.words.iter().map(|w| w.key.as_str()).collect();
        keys.join(" ")
    }
    /// The text as it was said, without the sign at its end. Words that did
    /// not stand side by side are set so.
    pub fn said(self) -> String {
        let mut out = String::new();
        let mut last: Option<&Word> = None;
        for word in self.words {
            match last {
                Some(l) if l.at + 1 == word.at => out.push_str(&self.text[l.to..word.from]),
                Some(_) => out.push(' '),
                None => {}
            }
            out.push_str(&self.text[word.from..word.to]);
            last = Some(word)
        }
        out
    }
    /// Whether it asks for an answer rather than for something to be done.
    pub fn asks(self) -> bool {
        let mut p = self;
        while let Some(rest) = p.after(&["hey sable", "hey", "sable", "okay", "ok"]) {
            p = rest
        }
        let Some(first) = p.words.first() else {
            return false;
        };
        match first.key.as_str() {
            "what" | "what's" | "whats" | "why" | "how" | "how's" | "when" | "where"
            | "where's" | "who" | "who's" | "which" | "should" | "does" | "did" | "is" | "are"
            | "am" | "was" | "were" | "if" | "explain" => true,
            "do" => p
                .after(&["do i", "do you", "do we", "do they", "do my"])
                .is_some(),
            _ => false,
        }
    }
    /// "Ten minutes", "an hour and a half", "25-minute".
    pub fn is_length(self) -> bool {
        let keys = self.keys();
        let (mut unit, mut count) = (false, false);
        let known = keys.split([' ', '-']).all(|w| {
            let digits = w.bytes().take_while(u8::is_ascii_digit).count();
            let (n, rest) = w.split_at(digits);
            let is_unit = matches!(
                rest,
                "second"
                    | "seconds"
                    | "sec"
                    | "secs"
                    | "s"
                    | "minute"
                    | "minutes"
                    | "min"
                    | "mins"
                    | "m"
                    | "hour"
                    | "hours"
                    | "hr"
                    | "hrs"
                    | "h"
            );
            unit |= is_unit;
            count |= !n.is_empty() || matches!(w, "a" | "an" | "half") || small(w).is_some();
            is_unit
                || !n.is_empty() && rest.is_empty()
                || matches!(w, "a" | "an" | "half" | "and" | "of")
                || small(w).is_some()
        });
        known && unit && count
    }
}

/// Zero to nineteen, and the tens.
fn small(word: &str) -> Option<u32> {
    const ONES: [&str; 20] = [
        "zero",
        "one",
        "two",
        "three",
        "four",
        "five",
        "six",
        "seven",
        "eight",
        "nine",
        "ten",
        "eleven",
        "twelve",
        "thirteen",
        "fourteen",
        "fifteen",
        "sixteen",
        "seventeen",
        "eighteen",
        "nineteen",
    ];
    const TENS: [&str; 8] = [
        "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
    ];
    let at = |list: &[&str]| list.iter().position(|w| *w == word).map(|n| n as u32);
    at(&ONES).or_else(|| Some((at(&TENS)? + 2) * 10))
}
/// A number in figures or in words, up to nine hundred ninety-nine.
pub fn figure(p: Part) -> Option<u32> {
    let keys = p.keys();
    if let Ok(n) = keys.parse() {
        return Some(n);
    }
    let words: Vec<&str> = keys.split([' ', '-']).filter(|w| *w != "and").collect();
    let below = |words: &[&str]| match words {
        [one] => small(one),
        [tens, one] => {
            let (t, o) = (small(tens)?, small(one)?);
            (t >= 20 && (1..10).contains(&o)).then_some(t + o)
        }
        _ => None,
    };
    match words.as_slice() {
        ["hundred"] => Some(100),
        [n, "hundred"] => {
            let n = if *n == "a" { 1 } else { small(n)? };
            (1..10).contains(&n).then_some(n * 100)
        }
        [n, "hundred", rest @ ..] => {
            let n = small(n).filter(|n| (1..10).contains(n))?;
            Some(n * 100 + below(rest)?)
        }
        rest => below(rest),
    }
}
/// A level from 0 to 100: "30 percent", "fifty", "half volume", "the maximum".
pub fn percent(p: Part) -> Option<u8> {
    let p = p.after(&["the", "about", "around"]).unwrap_or(p);
    let p = p.before(&["volume"]).unwrap_or(p);
    if p.is(&["half"]) {
        return Some(50);
    }
    if p.is(&["max", "maximum", "full", "full blast", "the max"]) {
        return Some(100);
    }
    let p = p.before(&["percent", "per cent", "%"]).unwrap_or(p);
    let n = match p.words {
        [one] => match one.key.strip_suffix('%') {
            Some(n) => n.parse().ok()?,
            None => figure(p)?,
        },
        _ => figure(p)?,
    };
    u8::try_from(n).ok().filter(|n| *n <= 100)
}

#[test]
fn numbers_are_read_in_figures_and_in_words() {
    let of = |s: &str| percent(Part::new(s, &tokens(s)));
    for (said, n) in [
        ("30", 30),
        ("30%", 30),
        ("30 percent.", 30),
        ("thirty per cent", 30),
        ("fifty-five", 55),
        ("ninety nine percent", 99),
        ("half volume", 50),
        ("the maximum", 100),
        ("a hundred", 100),
        ("one hundred percent", 100),
        ("zero", 0),
    ] {
        assert_eq!(of(said), Some(n), "{said}");
    }
    for wrong in [
        "101",
        "300",
        "twenty ten",
        "one five",
        "loud",
        "-5 degrees",
        "",
    ] {
        assert_eq!(of(wrong), None, "{wrong}");
    }
    let length = |s: &str| Part::new(s, &tokens(s)).is_length();
    for yes in [
        "ten minutes",
        "25-minute",
        "an hour and a half",
        "90s",
        "1 hour 5 minutes",
    ] {
        assert!(length(yes), "{yes}");
    }
    for no in [
        "ten",
        "minutes",
        "ten minutes of silence",
        "the pasta",
        "hour",
    ] {
        assert!(!length(no), "{no}");
    }
}
#[test]
fn the_text_stays_as_it_was_said() {
    let said = "Um, take a note: buy milk, eggs (2%) and, uh, Käse!";
    let words = tokens(said);
    let p = Part::new(said, &words);
    let note = p.after(&["take a note"]).unwrap();
    assert_eq!(note.said(), "buy milk, eggs (2%) and Käse");
    assert_eq!(p.parts().len(), 4);
    let (a, b) = note.parted(&["and"]).unwrap();
    assert_eq!(
        (a.said(), b.said()),
        ("buy milk, eggs (2%)".into(), "Käse".into())
    );
}
