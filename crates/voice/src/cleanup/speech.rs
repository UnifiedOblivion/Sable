//! Repair a single speaker's hesitations before layout. Work one line at
//! a time, on original spellings. Comparisons never replace the user's text.
//!
//! A rule fires only where its pattern settles what was meant. Whatever
//! could be read two ways stays as it was said.
use super::{abbreviated, is_filler, strip_edge_punct};
use platform_win::preferences::CleanupStrength;
use std::borrow::Cow;

type KeySpan = (u32, u32);

/// How far the repairs go.
#[derive(Clone, Copy)]
pub(super) struct Rules {
    /// Join a thought the recognizer broke at a pause.
    pub smooth: bool,
    pub strength: CleanupStrength,
}

impl Rules {
    fn light(self) -> bool {
        self.strength == CleanupStrength::Light
    }
}

pub(super) fn key_slice(word: &str) -> &str {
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
            buf.push(if ch == '’' {
                '\''
            } else {
                ch.to_ascii_lowercase()
            });
        }
    }
    (start, buf.len() as u32)
}

#[inline]
fn key_at(buf: &str, span: KeySpan) -> &str {
    &buf[span.0 as usize..span.1 as usize]
}

pub(super) fn dangling(word: &str) -> bool {
    matches!(
        word,
        "the"
            | "and"
            | "or"
            | "but"
            | "than"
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

/// A word that places what follows in time or space.
fn placing(word: &str) -> bool {
    matches!(
        word,
        "at" | "on"
            | "in"
            | "by"
            | "to"
            | "for"
            | "from"
            | "with"
            | "before"
            | "after"
            | "until"
            | "about"
            | "around"
            | "during"
            | "near"
            | "between"
    )
}

/// A word that can follow a corrected value without making it the subject
/// of a new sentence.
fn linking(word: &str) -> bool {
    placing(word)
        || matches!(
            word,
            "and"
                | "or"
                | "but"
                | "so"
                | "if"
                | "because"
                | "then"
                | "instead"
                | "today"
                | "tomorrow"
                | "tonight"
        )
}

/// A verb whose subject would be the value just before it: "actually
/// Tuesday works better" is a new sentence and corrects nothing by itself.
fn predicate(word: &str) -> bool {
    matches!(
        word,
        "is" | "are"
            | "was"
            | "were"
            | "isn't"
            | "wasn't"
            | "aren't"
            | "works"
            | "work"
            | "worked"
            | "doesn't"
            | "don't"
            | "didn't"
            | "does"
            | "did"
            | "do"
            | "will"
            | "won't"
            | "would"
            | "could"
            | "can"
            | "can't"
            | "should"
            | "might"
            | "may"
            | "must"
            | "has"
            | "had"
            | "have"
            | "seems"
            | "sounds"
            | "looks"
            | "makes"
            | "suits"
            | "came"
            | "comes"
            | "went"
            | "goes"
            | "needs"
            | "said"
            | "says"
            | "wants"
            | "wanted"
            | "i"
            | "we"
            | "they"
            | "he"
            | "she"
            | "it"
            | "you"
    )
}

fn determiner(word: &str) -> bool {
    matches!(
        word,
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
            | "these"
            | "those"
    )
}

/// A word that turns or limits what is said. A withdrawn stretch that holds
/// one may take back more than its value, so it is left alone.
fn limiting(word: &str) -> bool {
    word.ends_with("n't")
        || matches!(
            word,
            "no" | "not"
                | "never"
                | "cannot"
                | "without"
                | "if"
                | "unless"
                | "until"
                | "except"
                | "only"
                | "because"
        )
}

/// A verb that asks for an object, or a word that asks for a verb: a clause
/// that ends on one was given up before it said anything.
fn unfinished(word: &str) -> bool {
    dangling(word)
        || matches!(
            word,
            "send"
                | "forward"
                | "make"
                | "get"
                | "give"
                | "take"
                | "put"
                | "bring"
                | "show"
                | "tell"
                | "add"
                | "update"
                | "write"
                | "create"
                | "build"
                | "find"
                | "set"
                | "need"
                | "want"
                | "have"
                | "order"
                | "book"
                | "grab"
                | "use"
                | "is"
                | "are"
                | "was"
                | "were"
                | "does"
                | "do"
                | "did"
                | "should"
                | "would"
                | "could"
                | "can"
                | "will"
        )
}

/// A word no sentence ends on. A clause that stops there was given up,
/// whatever mark the recognizer put after it.
fn hanging(word: &str) -> bool {
    matches!(
        word,
        "the"
            | "a"
            | "an"
            | "my"
            | "our"
            | "your"
            | "their"
            | "and"
            | "or"
            | "but"
            | "than"
            | "because"
            | "if"
            | "unless"
            | "whether"
            | "including"
    )
}

fn helper(word: &str) -> bool {
    matches!(
        word,
        "is" | "are"
            | "was"
            | "were"
            | "does"
            | "do"
            | "did"
            | "should"
            | "would"
            | "could"
            | "can"
            | "will"
    )
}

/// Words that can stand before a "to" whose verb is left out: "I had to".
fn asks_for_to(word: &str) -> bool {
    matches!(
        word,
        "want"
            | "wants"
            | "wanted"
            | "need"
            | "needs"
            | "needed"
            | "have"
            | "has"
            | "had"
            | "going"
            | "like"
            | "trying"
            | "try"
            | "able"
            | "used"
            | "supposed"
            | "got"
    )
}

/// A word that makes what follows a further thing and not a second try.
fn adding(word: &str) -> bool {
    matches!(
        word,
        "too"
            | "also"
            | "another"
            | "more"
            | "again"
            | "both"
            | "plus"
            | "extra"
            | "additional"
            | "else"
    )
}

pub(super) fn number_word(word: &str) -> bool {
    matches!(
        word,
        "zero"
            | "one"
            | "two"
            | "three"
            | "four"
            | "five"
            | "six"
            | "seven"
            | "eight"
            | "nine"
            | "ten"
            | "eleven"
            | "twelve"
            | "thirteen"
            | "fourteen"
            | "fifteen"
            | "sixteen"
            | "seventeen"
            | "eighteen"
            | "nineteen"
            | "twenty"
            | "thirty"
            | "forty"
            | "fifty"
            | "sixty"
            | "seventy"
            | "eighty"
            | "ninety"
            | "hundred"
            | "thousand"
            | "million"
    )
}

/// "3", "$1,250", "6:45", "8%", "4pm", "14th" and "2.4.1", never "12-inch".
fn numeral(word: &str) -> bool {
    let s = word.trim_start_matches(['$', '£', '€']);
    let s = s.strip_suffix('%').unwrap_or(s);
    let digits = s
        .find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | ',' | ':')))
        .unwrap_or(s.len());
    s.starts_with(|c: char| c.is_ascii_digit())
        && matches!(
            &s[digits..],
            "" | "am" | "pm" | "k" | "m" | "st" | "nd" | "rd" | "th"
        )
}

/// Kinds of value that can stand in for each other. A correction is certain
/// where the word taken back and the word given are of one kind.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Slot {
    Number,
    Day,
    Month,
    Part,
    Side,
    Color,
    Size,
    Name,
}

/// The words that take something back, from a single "sorry" to "no wait".
struct Cue {
    len: usize,
    /// Two of them together, or one that means nothing else.
    strong: bool,
    scratch: bool,
    make: bool,
    word: &'static str,
}

#[derive(Default)]
struct Line<'a> {
    buf: String,
    words: Vec<Cow<'a, str>>,
    keys: Vec<KeySpan>,
}

impl<'a> Line<'a> {
    fn push(&mut self, word: &'a str) {
        let key = push_key(&mut self.buf, word);
        self.words.push(Cow::Borrowed(word));
        self.keys.push(key);
    }

    fn len(&self) -> usize {
        self.words.len()
    }

    /// The word at `i` in lower case without its marks, or nothing.
    fn k(&self, i: usize) -> &str {
        self.keys.get(i).map_or("", |&s| key_at(&self.buf, s))
    }

    fn ends(&self, i: usize, marks: &[char]) -> bool {
        self.words.get(i).is_some_and(|w| w.ends_with(marks))
    }

    fn cut(&mut self, from: usize, to: usize) {
        self.words.drain(from..to);
        self.keys.drain(from..to);
    }

    fn bare(&mut self, i: usize, marks: &[char]) {
        if let Some(w) = self.words.get_mut(i) {
            let len = w.trim_end_matches(marks).len();
            match w {
                Cow::Borrowed(s) => *s = &s[..len],
                Cow::Owned(s) => s.truncate(len),
            }
        }
    }

    fn lower(&mut self, i: usize) {
        let w = &self.words[i];
        if w.starts_with(|c: char| c.is_ascii_uppercase())
            && !w.chars().skip(1).any(char::is_uppercase)
            && !matches!(self.k(i), "i" | "i'm" | "i'll" | "i've" | "i'd")
        {
            self.words[i].to_mut()[..1].make_ascii_lowercase();
        }
    }

    /// Where the sentence that holds the word before `end` begins.
    fn sentence(&self, end: usize) -> usize {
        (1..end)
            .rev()
            .find(|&i| self.ends(i - 1, &['.', '?', '!', ':', ';']))
            .unwrap_or(0)
    }

    fn slot(&self, i: usize) -> Option<Slot> {
        let w = self.k(i);
        if w.is_empty() {
            return None;
        }
        if numeral(w) {
            return Some(Slot::Number);
        }
        // "The red one" and "this one" count nothing.
        if number_word(w)
            && (w != "one"
                || i == 0
                || !(determiner(self.k(i - 1))
                    || matches!(
                        self.k(i - 1),
                        "no" | "any" | "every" | "each" | "which" | "another"
                    )
                    || self.slot(i - 1).is_some()))
        {
            return Some(Slot::Number);
        }
        match w {
            "monday" | "tuesday" | "wednesday" | "thursday" | "friday" | "saturday" | "sunday"
            | "today" | "tomorrow" | "tonight" | "yesterday" => Some(Slot::Day),
            "january" | "february" | "april" | "june" | "july" | "august" | "september"
            | "october" | "november" | "december" => Some(Slot::Month),
            "may" | "march" if numeral(self.k(i + 1)) => Some(Slot::Month),
            "morning" | "afternoon" | "evening" | "night" => Some(Slot::Part),
            "left" => Some(Slot::Side),
            "right"
                if !matches!(
                    self.k(i + 1),
                    "now" | "away" | "after" | "before" | "there" | "here" | "then"
                ) =>
            {
                Some(Slot::Side)
            }
            "red" | "blue" | "green" | "yellow" | "black" | "white" | "orange" | "purple"
            | "pink" | "brown" | "grey" | "gray" => Some(Slot::Color),
            "small" | "medium" | "large" => Some(Slot::Size),
            _ => None,
        }
    }

    fn named(&self, i: usize) -> bool {
        let w = &self.words[i];
        w.starts_with(char::is_uppercase)
            && self.k(i).len() >= 2
            && !continuation(self.k(i))
            && !linking(self.k(i))
            && !determiner(self.k(i))
            && !self.k(i).starts_with("i'")
            && !predicate(self.k(i))
    }

    /// One past the last word of the value that starts at `i`.
    fn slot_end(&self, i: usize, slot: Slot) -> usize {
        let mut end = i + 1;
        let open = |at: usize| !self.ends(at - 1, &[',', '.', '?', '!', ';', ':']);
        match slot {
            Slot::Number if number_word(self.k(i)) => {
                while end < self.len() && open(end) && number_word(self.k(end)) {
                    end += 1;
                }
            }
            // "4 4 1 7" is one code.
            Slot::Number => {
                while end < self.len() && open(end) && numeral(self.k(end)) {
                    end += 1;
                }
            }
            Slot::Month if end < self.len() && open(end) && numeral(self.k(end)) => end += 1,
            _ => {}
        }
        end
    }

    fn cue(&self, i: usize) -> Option<Cue> {
        let mut cue = Cue {
            len: 0,
            strong: false,
            scratch: false,
            make: false,
            word: "",
        };
        let mut atoms = 0;
        loop {
            let j = i + cue.len;
            let (word, len) = match (self.k(j), self.k(j + 1)) {
                ("no", _) => ("no", 1),
                ("wait", _) => ("wait", 1),
                ("sorry", _) => ("sorry", 1),
                ("actually", _) => ("actually", 1),
                ("correction", _) => ("correction", 1),
                ("oh", "no" | "wait" | "sorry" | "actually") if cue.word != "oh" => ("oh", 1),
                ("hold" | "hang", "on") => ("wait", 2),
                ("scratch" | "strike", "that") => ("scratch", 2),
                ("make", "that") => ("make", 2),
                ("i", "mean") => ("mean", 2),
                ("i", "meant") => ("meant", 2),
                ("or", "rather") => ("rather", 2),
                _ => break,
            };
            // "No, no, no" is said for its weight.
            if word == cue.word {
                break;
            }
            if self.ends(j + len - 1, &['?', '!']) {
                return None;
            }
            atoms += usize::from(word != "oh");
            cue.strong |= matches!(word, "scratch" | "make" | "meant" | "rather");
            cue.scratch |= word == "scratch";
            cue.make |= word == "make";
            cue.word = word;
            cue.len += len;
        }
        cue.strong |= atoms >= 2;
        (atoms > 0).then_some(cue)
    }

    /// Take back what a spoken correction took back, and no more than that.
    fn correct(&mut self) {
        let mut i = 1;
        while i < self.len() {
            i = match self.cue(i) {
                Some(cue) => self.resolve(i, &cue).map_or(i + cue.len, |at| at.max(1)),
                None => i + 1,
            };
        }
    }

    fn resolve(&mut self, i: usize, cue: &Cue) -> Option<usize> {
        let dash = matches!(self.words[i - 1].as_ref(), "—" | "–" | "-" | "..." | "…");
        let end = i - usize::from(dash);
        if end == 0 || self.ends(end - 1, &['?', '!', ':', ';']) {
            return None;
        }
        let stopped = !dash && self.ends(end - 1, &['.']);
        if stopped && !cue.strong && cue.word != "actually" {
            return None;
        }
        let pause = dash || stopped || self.ends(end - 1, &[',', '…', '—', '–']);
        let next = i + cue.len;
        // "I can't do Monday, sorry. Thursday instead?" is an apology.
        if !cue.strong && matches!(cue.word, "sorry" | "actually") && self.ends(next - 1, &['.']) {
            return None;
        }
        // "There is no wait" and "she said no" answer nothing here.
        if cue.word == "no" && !(pause && self.ends(i, &[','])) {
            return None;
        }
        // "I need to scratch that off the list."
        if cue.scratch
            && !pause
            && (limiting(self.k(end - 1))
                || matches!(
                    self.k(end - 1),
                    "to" | "can"
                        | "could"
                        | "should"
                        | "you"
                        | "i"
                        | "we"
                        | "please"
                        | "just"
                        | "and"
                        | "me"
                        | "will"
                ))
        {
            return None;
        }
        let from = self.sentence(end);
        if cue.word == "no"
            && (from..end)
                .any(|j| matches!(self.k(j), "not" | "never") || self.k(j).ends_with("n't"))
        {
            return None;
        }
        // "The small, actually the large one."
        if end >= from + 2
            && determiner(self.k(next))
            && self.k(end - 2) == self.k(next)
            && self.slot(next + 1).is_some()
            && self.slot(next + 1) == self.slot(end - 1)
            && (next + 2 >= self.len()
                || self.ends(next + 1, &[',', '.', ';'])
                || linking(self.k(next + 2))
                || matches!(self.k(next + 2), "one" | "ones"))
        {
            self.cut(end - 2, next);
            return Some(end);
        }
        if next < self.len() {
            if let Some(at) = self.swap(from, end, next, cue, pause) {
                return Some(at);
            }
            if !cue.make && pause | cue.scratch {
                if let Some(at) = self.restate(from, end, next, cue) {
                    return Some(at);
                }
            }
        }
        // Nothing says how far back "scratch that" reaches, so it takes a
        // sentence only where the sentence is one short thought.
        let whole = !(from..end - 1).any(|j| self.ends(j, &[',', '—', '–', '…']));
        (cue.scratch && whole && end - from <= 14 && (pause || self.ends(next - 1, &[',', '.'])))
            .then(|| {
                self.cut(from, next);
                from
            })
    }

    /// "Tuesday, no wait, Wednesday": one value for another of its kind.
    /// Words said between the two stay with the new one.
    fn swap(
        &mut self,
        from: usize,
        end: usize,
        next: usize,
        cue: &Cue,
        pause: bool,
    ) -> Option<usize> {
        let slot = self.slot(next).or_else(|| {
            (end > from + 1 && self.named(next) && self.named(end - 1)).then_some(Slot::Name)
        })?;
        let mut old = if slot == Slot::Name {
            end - 1
        } else {
            (from.max(end.saturating_sub(6))..end)
                .rev()
                .find(|&j| self.slot(j) == Some(slot))?
        };
        let old_end = self.slot_end(old, slot);
        let new_end = self.slot_end(next, slot);
        if slot == Slot::Number {
            // "Twenty five" goes as one. Of "4 4 7 1", as many digits go as
            // came back.
            let worded = number_word(self.k(old));
            let same = |w: &str| if worded { number_word(w) } else { numeral(w) };
            while old > from
                && same(self.k(old - 1))
                && !self.ends(old - 1, &[',', '.', ';', ':'])
                && (worded || old_end - old < new_end - next)
            {
                old -= 1;
            }
            if !worded && numeral(self.k(next)) && old_end - old != new_end - next {
                return None;
            }
        }
        let after = self.k(new_end);
        // "Monday, sorry, Tuesday too" wants both days. "Four more" is a count.
        if !cue.scratch
            && (adding(after) && (slot != Slot::Number || matches!(after, "too" | "also"))
                || after == "as" && self.k(new_end + 1) == "well")
        {
            return None;
        }
        // "I can't do Monday, sorry, Tuesday" turns down one day and offers
        // the other.
        if !cue.strong
            && matches!(cue.word, "sorry" | "actually")
            && (from..end).any(|j| {
                let w = self.k(j);
                w.ends_with("n't") || matches!(w, "no" | "not" | "never" | "cannot")
            })
        {
            return None;
        }
        let closed =
            new_end == self.len() || self.ends(new_end - 1, &[',', '.', '?', '!', ';', ':']);
        let mild = slot == Slot::Name || matches!(cue.word, "actually") && !cue.strong;
        let was_lower = self.words[old].starts_with(char::is_lowercase);
        let common = !matches!(slot, Slot::Name | Slot::Month)
            && !(slot == Slot::Day && self.k(next).ends_with("day") && self.k(next) != "today");
        if old_end >= end {
            if !(closed || linking(after) || !mild && !predicate(after)) {
                return None;
            }
        } else {
            if !pause || end - old_end > 3 {
                return None;
            }
            if after.is_empty() || after != self.k(old_end) {
                if !(closed || linking(after) && !mild) {
                    return None;
                }
                // The new value takes the old one's place.
                let mark = self.words[new_end - 1]
                    .chars()
                    .last()
                    .filter(|c| matches!(c, '.' | '?' | '!'));
                self.bare(new_end - 1, &[',', '.', '?', '!', ';', ':']);
                if was_lower && common {
                    self.lower(next);
                }
                let words: Vec<_> = self.words[next..new_end].to_vec();
                let keys: Vec<_> = self.keys[next..new_end].to_vec();
                let tail = end - old_end;
                self.bare(end - 1, &[',', '.', '…', '—', '–']);
                self.cut(end, new_end);
                let last = old + words.len() + tail - 1;
                self.words.splice(old..old_end, words);
                self.keys.splice(old..old_end, keys);
                if let Some(mark) = mark {
                    self.words[last].to_mut().push(mark);
                }
                return Some(last + 1);
            }
        }
        if was_lower && common {
            self.lower(next);
        }
        let last = old + (new_end - next) - 1;
        self.cut(old, next);
        // The comma that closed the aside goes with it.
        if pause && placing(self.k(last + 1)) {
            self.bare(last, &[',']);
        }
        Some(last + 1)
    }

    /// "To Boston, no wait, to Denver": said again from a word that was
    /// already there. What came before that word stays.
    fn restate(&mut self, from: usize, end: usize, next: usize, cue: &Cue) -> Option<usize> {
        let mut best = (0, 0, 0);
        for at in from.max(end.saturating_sub(12))..end {
            let run = (0..end - at)
                .take_while(|&n| next + n < self.len() && self.k(at + n) == self.k(next + n))
                .take_while(|&n| !self.k(at + n).is_empty())
                .count();
            if run > 0 && run >= best.0 {
                best = (run, at, if run == best.0 { best.2 + 1 } else { 1 });
            }
        }
        let (run, at, times) = best;
        if run == 0
            || next + run >= self.len()
            || at > from && limiting(self.k(at - 1))
            || (at + 1..end).any(|j| limiting(self.k(j)) && j >= at + run)
        {
            return None;
        }
        let stop = (next..self.len())
            .find(|&j| self.ends(j, &[',', '.', '?', '!', ';', ':']))
            .map_or(self.len(), |j| j + 1);
        // "Actually, we should invite Kim too" leaves Pat invited.
        if !cue.scratch
            && (next..stop).any(|j| {
                adding(self.k(j))
                    || self.k(j) == "first"
                    || self.k(j) == "as" && self.k(j + 1) == "well"
            })
        {
            return None;
        }
        let clause = at == from || self.ends(at - 1, &[',']);
        // "We need milk. Actually, we need to talk." After a full stop only
        // a sentence of the same shape takes the first one's place.
        let shaped = !self.ends(end - 1, &['.']) || end - at == stop - next;
        let certain = if cue.strong {
            run >= 2
                || times == 1
                    && (!determiner(self.k(at))
                        || end - at <= 3
                            && (from..end).filter(|&j| determiner(self.k(j))).count() == 1)
        } else {
            // One word asks for more: the whole clause again, a phrase of the
            // same shape ("the red one, I mean the blue one"), or a place for
            // a place ("to Leeds, hang on, to York").
            end - at == 2
                && placing(self.k(at))
                && self.named(end - 1)
                && self.named(next + 1)
                && (next + 2 >= self.len()
                    || self.ends(next + 1, &[',', '.', ';'])
                    || linking(self.k(next + 2)))
                || clause && shaped && run >= 2 && matches!(cue.word, "actually" | "sorry" | "wait")
                || end - at >= 2
                    && end - at == stop - next
                    && self.k(end - 1) == self.k(stop - 1)
                    && matches!(cue.word, "mean" | "sorry" | "actually")
        };
        if !certain {
            return None;
        }
        // The same word keeps the capital it had where it stood.
        if at + 1 < end {
            self.words[next] = std::mem::replace(&mut self.words[at], Cow::Borrowed(""));
        }
        self.cut(at, next);
        Some(at + 1)
    }

    /// Asides that say nothing, only where commas or a word that cannot stand
    /// before them mark them as asides. "Do you know", "I mean it" and "like
    /// the previous version" are not filler.
    fn drop_tics(&mut self) {
        let mut i = 0;
        while i < self.len() {
            // The tag has to end a thought or an aside. "Or whatever
            // format works" and "or something like that one" have objects.
            let tag = match (self.k(i), self.k(i + 1)) {
                ("and", "whatnot") | ("or", "whatever") => 2,
                ("or", "something") if self.k(i + 2) == "like" && self.k(i + 3) == "that" => 4,
                _ => 0,
            };
            if tag > 0 && i > 0 && !self.ends(i - 1, &['.', '!', '?', ':']) {
                let end = i + tag;
                let mark = self.words[end - 1]
                    .chars()
                    .last()
                    .filter(|c| ".,!?;".contains(*c));
                if end == self.len() || mark.is_some() {
                    if self.k(i) == "or"
                        && (self.sentence(i)..i)
                            .rev()
                            .take_while(|&j| j == i - 1 || !self.ends(j, &[',', ';']))
                            .any(|j| numeral(self.k(j)) || number_word(self.k(j)))
                    {
                        i = end;
                        continue;
                    }
                    if i >= 2
                        && self.k(i) == "or"
                        && self.ends(i - 2, &[','])
                        && !self.ends(i - 1, &[','])
                    {
                        self.bare(i - 2, &[',']);
                        let last = self.words[i - 1].to_mut();
                        last.insert_str(0, "or ");
                    }
                    self.bare(i - 1, &[',']);
                    if let Some(c) = mark {
                        self.words[i - 1].to_mut().push(c);
                    }
                    self.cut(i, end);
                    continue;
                }
            }
            let pair = matches!((self.k(i), self.k(i + 1)), ("you", "know") | ("i", "mean"));
            let single = matches!(self.k(i), "like" | "basically");
            if !(pair || single) {
                i += 1;
                continue;
            }
            let boundary = i == 0 || self.ends(i - 1, &[',', '.', '?', '!', '…', '—', '–']);
            let aside = i > 0 && self.ends(i - 1, &[',']);
            let len = 1 + usize::from(pair);
            let last = i + len - 1;
            let next = self.k(i + len);
            let drop = if single {
                self.ends(i, &[','])
                    && i + 1 < self.len()
                    && (aside || boundary && self.k(i) == "like")
            } else if boundary && self.ends(last, &[',']) && i + len < self.len() {
                // "Call someone, I mean, a roofer" says it better the second
                // time, and which words it replaces is not settled.
                !(aside && self.k(i) == "i" && determiner(next))
            } else if aside && i >= 3 && self.k(i) == "you" && i + len >= self.len() {
                // "It's hard to park there, you know."
                !self.ends(last, &['?', '!'])
            } else if aside && i >= 3 && self.k(i) == "you" && self.ends(last, &['.']) {
                true
            } else {
                // "We need to you know move it."
                self.k(i) == "you"
                    && !self.ends(last, &['.', '?', '!', ','])
                    && i > 0
                    && matches!(self.k(i - 1), "to" | "the" | "a" | "an" | "my" | "our")
                    && !next.is_empty()
                    && !(determiner(next)
                        || predicate(next)
                        || matches!(
                            next,
                            "what"
                                | "how"
                                | "who"
                                | "if"
                                | "where"
                                | "when"
                                | "why"
                                | "him"
                                | "them"
                                | "me"
                                | "us"
                                | "about"
                                | "and"
                                | "or"
                        ))
            };
            if !drop {
                i += 1;
                continue;
            }
            let stop = self.ends(last, &['.']);
            // The comma stays where a new clause follows it.
            let clause = matches!(next, "so" | "but" | "and" | "or" | "because")
                || speaker(next.split('\'').next().unwrap_or(""));
            if (stop || !clause) && i > 0 {
                self.bare(i - 1, &[',']);
            }
            if stop && i > 0 {
                self.words[i - 1].to_mut().push('.');
            }
            self.cut(i, i + len);
        }
    }

    /// Join a sentence the recognizer ended at a pause to the rest of its
    /// thought.
    fn join_stops(&mut self) {
        for i in 1..self.len() {
            let prev = self.words[i - 1].as_ref();
            let last = self.k(i - 1);
            let next = self.k(i);
            if !(prev.ends_with('.') || prev.ends_with('…')) || next.is_empty() {
                continue;
            }
            let worded = prev.chars().any(|c| c.is_ascii_lowercase());
            if !worded && !numeral(last) || prev.trim_end_matches('.').contains('.') {
                continue;
            }
            let from = self.sentence(i);
            if last == "an"
                && (from..i).any(|j| {
                    matches!(
                        self.k(j),
                        "der"
                            | "die"
                            | "das"
                            | "kommt"
                            | "kommen"
                            | "am"
                            | "wir"
                            | "ich"
                            | "sie"
                            | "er"
                            | "es"
                    )
                })
            {
                continue;
            }
            let fragment = self.fragment(from, i);
            if !fragment && !(worded && self.runs_on(i)) {
                continue;
            }
            self.bare(i - 1, &['.', '…']);
            if fragment || continuation(self.k(i)) {
                self.lower(i);
            }
        }
    }

    fn runs_on(&self, i: usize) -> bool {
        let last = self.k(i - 1);
        let next = self.k(i);
        let before = i.checked_sub(2).map(|j| self.k(j)).unwrap_or("");
        let subject = matches!(
            next,
            "i" | "we" | "she" | "he" | "you" | "they" | "it" | "there" | "this" | "that"
        );
        let wanting = matches!(
            before,
            "had"
                | "have"
                | "need"
                | "want"
                | "wanted"
                | "trying"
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
        );
        // "I had to. They insisted.", "it was taken care of. As long as" and
        // "someone to listen to. Kim had news" are complete: a preposition
        // can close a sentence, and what follows has a clause of its own.
        let stranded = matches!(
            last,
            "to" | "of" | "for" | "with" | "from" | "into" | "without"
        ) && (matches!(
            next,
            "but"
                | "and"
                | "so"
                | "then"
                | "if"
                | "when"
                | "whenever"
                | "as"
                | "because"
                | "or"
                | "now"
                | "however"
        ) || matches!(
            next.split('\'').next(),
            Some("i" | "we" | "she" | "he" | "they")
        ) || subject && (predicate(self.k(i + 1)) || last == "to" && wanting)
            || !subject
                && (determiner(next) || !continuation(next))
                && self.whole(i, last == "to" && wanting));
        // "It was anything but. It was a disaster."
        let stranded = stranded
            || last == "but"
                && i >= 2
                && matches!(self.k(i - 2), "anything" | "everything" | "nothing");
        let dependent = dangling(last) && !stranded;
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
        ) && !subject
            // "I would if I can. If I can" and "we can. The door" are whole.
            && !dangling(next)
            && continuation(next);
        // "Stop by." is whole. "I need it by. Friday." is not.
        let placed = matches!(last, "by" | "at" | "on" | "in" | "before" | "after")
            && matches!(
                self.slot(i),
                Some(Slot::Number | Slot::Day | Slot::Month | Slot::Part)
            )
            // "Before. One came from her books" starts again.
            && !predicate(self.k(i + 1));
        dependent || modal || placed
    }

    /// Whether the sentence at `i` stands without the words before it. One
    /// that only names something is the end of the last: "Maya on Friday".
    /// After "trying to" any length can follow, since a verb is due.
    fn whole(&self, i: usize, verb_due: bool) -> bool {
        let end = (i..self.len())
            .find(|&j| self.ends(j, &['.', '?', '!', ',']) && !abbreviated(&self.words[j]))
            .unwrap_or(self.len() - 1);
        self.ends(end, &[',']) && (end == i || !verb_due)
            || predicate(self.k(i)) && !verb_due
            || end - i >= 6 && !verb_due
            || (i + 1..=end).any(|j| {
                let word = self.k(j);
                predicate(word) && !speaker(word)
                    || !verb_due
                        && (word.len() > 4 && word.ends_with("ed")
                            || matches!(
                                word,
                                "began"
                                    | "took"
                                    | "got"
                                    | "left"
                                    | "told"
                                    | "gave"
                                    | "made"
                                    | "found"
                                    | "knew"
                                    | "thought"
                                    | "saw"
                                    | "called"
                                    | "wrote"
                                    | "sent"
                            ))
            })
    }

    /// Whether the sentence at `i` is a piece of the one before it: a reason
    /// or a condition with no clause of its own, or a bare time.
    fn fragment(&self, from: usize, i: usize) -> bool {
        if i - from < 3 || i + 1 >= self.len() {
            return false;
        }
        let Some(stop) = (i..self.len().min(i + 13)).find(|&j| {
            self.ends(j, &[',', '.', '?', '!', ';', ':']) && !abbreviated(&self.words[j])
        }) else {
            return false;
        };
        if !self.ends(stop, &['.']) {
            return false;
        }
        let len = stop + 1 - i;
        match self.k(i) {
            "because" | "unless" | "until" | "including" => len >= 2,
            "if" => (2..=5).contains(&len),
            "on" | "at" | "by" | "before" | "after" => {
                (2..=3).contains(&len)
                    && matches!(
                        self.slot(i + 1),
                        Some(Slot::Number | Slot::Day | Slot::Month)
                    )
                    && (len == 2
                        || matches!(self.slot(i + 2), Some(Slot::Part | Slot::Number))
                        || matches!(self.k(i + 2), "am" | "pm"))
            }
            _ => false,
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

/// Whether a clause stopped before it was done. "I'll do what I can", "the
/// one I want" and "I had to" are finished, though they end on a word that
/// often asks for more.
fn broken_off(clause: &[KeySpan], end: &str, ahead: &[KeySpan], buf: &str) -> bool {
    let last = clause.len() - 1;
    let k = |i: usize| key_at(buf, clause[i]);
    let subject = |i: usize| speaker(k(i).split('\'').next().unwrap_or(""));
    let (word, before) = (k(last), k(last - 1));
    if hanging(word) {
        // "I got an A", "anything but", "as if", "just because".
        return !(end.starts_with('A')
            || matches!(
                before,
                "anything" | "everything" | "nothing" | "as" | "just" | "what"
            ));
    }
    if end.ends_with('.') && !end.ends_with("..") {
        return false;
    }
    let asks = matches!(
        k(0),
        "what" | "when" | "where" | "how" | "why" | "who" | "which"
    );
    let nested = (1..last).any(|i| {
        matches!(
            k(i),
            "what"
                | "when"
                | "where"
                | "how"
                | "why"
                | "who"
                | "which"
                | "that"
                | "as"
                | "than"
                | "if"
        ) || subject(i)
            && !helper(k(i - 1))
            && !matches!(
                k(i - 1),
                "think" | "guess" | "hope" | "believe" | "said" | "say" | "and" | "but" | "so"
            )
    });
    if nested {
        return false;
    }
    if helper(word) {
        return (asks || end.ends_with(['…', '—', '–', '.']))
            && !subject(last - 1)
            && !matches!(before, "this" | "that" | "there" | "here" | "to");
    }
    if word == "to" && asks_for_to(before) {
        return ahead.iter().take(6).any(|&w| key_at(buf, w) == "to");
    }
    if dangling(word) {
        return !asks;
    }
    unfinished(word)
        && !asks
        && (subject(last - 1)
            || helper(before)
            || matches!(before, "please" | "just" | "me" | "us" | "let's")
            || before == "to" && last >= 2 && asks_for_to(k(last - 2)))
}

/// Where a clause that was given up began: "Can you send, can you forward
/// the lease". Both start alike, the first stops before its object, and the
/// second goes on past the same place.
fn given_up(
    out: &[Cow<'_, str>],
    norm: &[KeySpan],
    end: usize,
    cut_off: bool,
    ahead: &[KeySpan],
    ahead_words: &[Cow<'_, str>],
    buf: &str,
) -> Option<usize> {
    let marks = [',', '.', '?', '!', ':', ';', '…', '—', '–'];
    let from = (1..end)
        .rev()
        .find(|&j| out[j - 1].ends_with(marks))
        .unwrap_or(0);
    let clause = &norm[from..end];
    if !(2..=8).contains(&clause.len()) || !broken_off(clause, &out[end - 1], ahead, buf) {
        return None;
    }
    let shared = clause
        .iter()
        .zip(ahead)
        .take_while(|(&a, &b)| key_at(buf, a) == key_at(buf, b))
        .count();
    if shared == clause.len() || clause[shared..].iter().any(|&w| limiting(key_at(buf, w))) {
        return None;
    }
    // "I can write, I can build, I can do anything" is a list of three.
    let earlier = (1..from)
        .rev()
        .find(|&j| out[j - 1].ends_with(marks))
        .unwrap_or(0);
    if from > 0
        && out[from - 1].ends_with(',')
        && shared > 0
        && norm[earlier..from].len() >= shared
        && spans_equal(&norm[earlier..earlier + shared], &clause[..shared], buf)
    {
        return None;
    }
    // "I'll" is a subject and a verb.
    let weight = clause[..shared]
        .iter()
        .map(|&w| 1 + usize::from(key_at(buf, w).contains('\'')))
        .sum::<usize>();
    let root = |w: KeySpan| key_at(buf, w).split('\'').next().unwrap_or("");
    let first = root(clause[0]);
    let same_speaker = speaker(first) && first == root(ahead[0]);
    // "The more common a crime is, the more ..." opens alike on purpose.
    if !(speaker(first)
        || matches!(
            first,
            "can"
                | "could"
                | "would"
                | "will"
                | "should"
                | "do"
                | "does"
                | "did"
                | "is"
                | "are"
                | "what"
                | "when"
                | "where"
                | "how"
                | "why"
                | "who"
                | "let"
                | "please"
                | "there"
                | "that"
        ))
    {
        return None;
    }
    let goes_on = ahead_words
        .iter()
        .position(|w| w.ends_with(marks))
        .map_or(ahead_words.len(), |j| j + 1);
    ((weight >= 2 || cut_off && same_speaker) && goes_on >= shared + 2).then_some(from)
}

/// Whether a line is German, Portuguese, Dutch or Nordic. "Um" and "er"
/// carry meaning there and are never sounds to drop. One word that English
/// never uses settles it, or two that an English line could hold one of.
pub(super) fn foreign(raw: &str) -> bool {
    let mut maybe = 0;
    raw.split_whitespace().any(|w| {
        match key_slice(w).to_lowercase().as_str() {
            "ich" | "und" | "nicht" | "wir" | "uns" | "eine" | "einen" | "einem" | "einer"
            | "für" | "wenn" | "weil" | "heute" | "morgen" | "uhr" | "kommt" | "kommen"
            | "haben" | "sind" | "kann" | "auch" | "aber" | "noch" | "geht" | "ihn" | "ihm"
            | "não" | "uma" | "você" | "eu" | "está" | "isso" | "quero" | "é" | "muito"
            | "hoje" | "também" | "preciso" | "tenho" | "amanhã" | "obrigado" | "obrigada"
            | "niet" | "ik" | "wij" | "nog" | "voor" | "ons" | "ook" | "maar" | "naar"
            | "morgenochtend" | "vandaag" => maybe += 2,
            "der" | "das" | "ist" | "mit" | "auf" | "zu" | "sie" | "para" | "com" | "por"
            | "que" | "het" | "een" | "tem" | "bitte" | "wo" => maybe += 1,
            _ => {}
        }
        maybe >= 2
    }) || super::tongue::has_um(raw)
}

fn line(raw: &str, rules: Rules) -> String {
    let count = raw.split_whitespace().count();
    if count == 0 {
        return String::new();
    }
    let mut said = Line {
        buf: String::with_capacity(raw.len()),
        words: Vec::with_capacity(count),
        keys: Vec::with_capacity(count),
    };
    let mut other_language = None;
    let (mut hinted, mut chatty) = (false, false);
    let mut tokens = raw.split_whitespace().peekable();
    while let Some(word) = tokens.next() {
        if matches!(key_slice(word), "ähm" | "Ähm" | "äh" | "Äh")
            || is_filler(word.trim_end_matches(['…', '—', '–']))
            // "Uh huh" and "uh oh" are words.
            && !tokens
                .peek()
                .is_some_and(|n| ["huh", "oh"].iter().any(|w| key_slice(n).eq_ignore_ascii_case(w)))
            && !*other_language.get_or_insert_with(|| foreign(raw))
        {
            // Commas around the sound were its own where the words on either
            // side need each other.
            let last = said.len().wrapping_sub(1);
            if tokens.peek().is_some()
                && (unfinished(said.k(last))
                    || placing(said.k(last))
                    || matches!(said.k(last), "be" | "it's" | "that's" | "very"))
            {
                said.bare(last, &[',']);
            }
            continue;
        }
        said.push(word);
        let key = said.k(said.len() - 1);
        hinted |= matches!(
            key,
            "no" | "wait"
                | "sorry"
                | "actually"
                | "correction"
                | "that"
                | "mean"
                | "meant"
                | "rather"
                | "on"
        );
        chatty |= matches!(
            key,
            "know" | "mean" | "like" | "basically" | "whatever" | "whatnot"
        );
    }
    if said.len() == 0 {
        // "Hmm." can be the whole answer. "Um." never is.
        let answer = raw.split_whitespace().any(|w| {
            matches!(
                key_slice(w).to_ascii_lowercase().as_str(),
                "hmm" | "hm" | "ah" | "ahh"
            )
        });
        return if answer {
            raw.trim().into()
        } else {
            String::new()
        };
    }
    // A repeated preposition with an explicit replacement weekday.
    // "Nein, am Donnerstag nicht" on its own is not a correction.
    if said.keys.iter().any(|&k| key_at(&said.buf, k) == "nein") {
        let day = |s: &str| {
            matches!(
                s,
                "montag"
                    | "dienstag"
                    | "mittwoch"
                    | "donnerstag"
                    | "freitag"
                    | "samstag"
                    | "sonntag"
            )
        };
        for i in (2..said.len()).rev() {
            if said.k(i) != "nein" || !said.ends(i, &[',']) || !day(said.k(i + 2)) {
                continue;
            }
            let verb = usize::from(said.k(i - 1) == "verschieben");
            if let Some(start) = i.checked_sub(2 + verb) {
                if matches!(said.k(start), "auf" | "am")
                    && !(said.sentence(i)..i)
                        .any(|j| said.k(j) == "nicht" || said.k(j).starts_with("kein"))
                    && day(said.k(start + 1))
                    && said.k(start) == said.k(i + 1)
                    && said.ends(i - 1, &[','])
                {
                    said.words.swap(start + 1, i + 2);
                    said.keys.swap(start + 1, i + 2);
                    if verb == 1 {
                        let punctuation = said.words[start + 1]
                            .trim_end_matches(['.', '!', '?'])
                            .len();
                        let end = said.words[start + 1][punctuation..].to_owned();
                        said.bare(start + 1, &['.', '!', '?']);
                        said.bare(i - 1, &[',']);
                        said.words[i - 1].to_mut().push_str(&end);
                    }
                    said.cut(i, i + 3);
                }
            }
        }
    }
    if hinted {
        said.correct();
    }
    if chatty {
        said.drop_tics();
    }
    let mut said = without_restarts(said);
    if rules.smooth && !rules.light() {
        said.join_stops();
    }
    let mut joined = String::with_capacity(raw.len());
    for (idx, word) in said.words.iter().enumerate() {
        if idx > 0 {
            joined.push(' ');
        }
        joined.push_str(word);
    }
    joined
}

fn speaker(word: &str) -> bool {
    matches!(word, "i" | "we" | "they" | "it" | "you" | "he" | "she")
}

/// Whether the word at `at` begins a clause. "It, it works" is a stutter.
/// "If you like it, it stays" and "people like you, you know" are not.
fn opens_clause(out: &[Cow<'_, str>], norm: &[KeySpan], at: usize, buf: &str) -> bool {
    at == 0
        || out[at - 1].ends_with([',', '.', '?', '!', ':', ';', '…', '—', '–'])
        || matches!(
            key_at(buf, norm[at - 1]),
            "and"
                | "but"
                | "so"
                | "that"
                | "because"
                | "if"
                | "when"
                | "then"
                | "think"
                | "or"
                | "while"
                | "where"
                | "how"
                | "why"
                | "what"
                | "said"
                | "hope"
                | "guess"
                | "now"
        )
}

/// Work backwards from each possible join. Only discard an exact first
/// copy, or a clause that stopped before it said anything. Keep the final
/// copy's punctuation and any newly supplied detail.
fn without_restarts(said: Line<'_>) -> Line<'_> {
    let Line {
        buf: key_buf,
        mut words,
        keys,
    } = said;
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
        // "The worker shouldn't, it shouldn't hang." Keep the named
        // subject. Do not cross a stop, switch speakers or lose a hedge.
        if end >= 2
            && last.ends_with(',')
            && ki == "it"
            && i + 2 < keys.len()
            && matches!(
                key_at(&key_buf, norm[end - 1]),
                "shouldn't" | "wouldn't" | "couldn't" | "doesn't" | "can't" | "mustn't"
            )
            && key_at(&key_buf, norm[end - 1]) == key_at(&key_buf, keys[i + 1])
            && !speaker(key_at(&key_buf, norm[end - 2]))
            && !speaker(key_at(&key_buf, keys[i + 2]))
            && !words[i + 2..]
                .iter()
                .take_while(|w| !w.ends_with(['.', '?', '!']))
                .any(|w| w.ends_with(','))
        {
            out.truncate(end - 1);
            norm.truncate(end - 1);
            continue;
        }
        if pause {
            // An abandoned opening with no object can be restated in a
            // different tense. Require the same speaker and a correction or
            // cut-off. Never carry this across a name, negation or condition.
            let correction =
                matches!(ki, "actually" | "sorry" | "rather") && words[i].ends_with(',');
            let start = i + usize::from(correction);
            let restart = (correction || stop || last.ends_with(['…', '—', '–']))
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
            let cut_off = stop || last.ends_with(['…', '—', '–']) || last.ends_with("..");
            if let Some(cut) =
                given_up(&out, &norm, end, cut_off, &keys[i..], &words[i..], &key_buf)
            {
                if out[cut].starts_with(char::is_lowercase)
                    && !words[i].chars().skip(1).any(char::is_uppercase)
                    && !matches!(ki, "i")
                    && !ki.starts_with("i'")
                {
                    words[i].to_mut()[..1].make_ascii_lowercase();
                }
                out.truncate(cut);
                norm.truncate(cut);
                out.push(std::mem::replace(&mut words[i], Cow::Borrowed("")));
                norm.push(keys[i]);
                continue;
            }
        }
        if end != 0
            && key_at(&key_buf, norm[end - 1]) == ki
            && i + 1 < keys.len()
            && (stop || last.ends_with([',', '…', '—', '–']))
            && (super::dup_word_key(ki).is_some()
                || ki == "off" && matches!(key_at(&key_buf, keys[i + 1]), "this" | "that" | "the"))
            && (!speaker(ki) || opens_clause(&out, &norm, end - 1, &key_buf))
            // "You don't, don't you?"
            && (speaker(ki)
                || !speaker(key_at(&key_buf, keys[i + 1]))
                || !words[i + 1].ends_with('?'))
            // "The place they come to, to rest."
            && (ki != "to"
                || end >= 2 && asks_for_to(key_at(&key_buf, norm[end - 2])))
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
                let at = end - n;
                let tail = key_at(&key_buf, phrase[n - 1]);
                let hangs = hanging(tail) || matches!(tail, "i" | "we" | "they" | "he" | "she");
                let closed = words[i + n - 1].ends_with([',', '.', '?', '!', ';', ':']);
                let opens =
                    at == 0 || out[at - 1].ends_with([',', '.', '?', '!', ':', ';', '…', '—', '–']);
                let negative_restart = n == 2
                    && speaker(key_at(&key_buf, phrase[0]))
                    && matches!(
                        tail,
                        "haven't"
                            | "hasn't"
                            | "hadn't"
                            | "didn't"
                            | "wouldn't"
                            | "couldn't"
                            | "shouldn't"
                            | "can't"
                            | "don't"
                            | "doesn't"
                    )
                    && !closed
                    && i + n < keys.len()
                    && !speaker(key_at(&key_buf, keys[i + n]));
                let resumes = negative_restart
                    || n >= 3
                        && !closed
                        && (tail == "to" && asks_for_to(key_at(&key_buf, phrase[n - 2]))
                            || keys
                                .get(i + n)
                                .is_some_and(|&k| key_at(&key_buf, k) == "and"));
                if last.ends_with('.') && !last.ends_with("..") {
                    // "Stay where you are. You are welcome." and "I don't
                    // know if I can. If I can, I will." The stop was meant,
                    // and what follows is a sentence of its own.
                    if words[i + n - 1].ends_with(',') || !opens && !hangs {
                        continue;
                    }
                } else if pause && !hangs {
                    // "Let it go, let it go" and "on, and on, and on" are
                    // said for their weight. A restart goes on after the
                    // second telling. "Such as they are, they are set out"
                    // tells two things.
                    if closed && last.ends_with(',')
                        || matches!(key_at(&key_buf, phrase[0]), "and" | "or" | "nor")
                        // "Ask her what she wants to do, she wants to do a lot."
                        || at > 0
                            && !opens
                            && speaker(key_at(&key_buf, phrase[0]))
                            && matches!(
                                key_at(&key_buf, norm[at - 1]),
                                "what" | "where" | "when" | "who" | "how" | "why" | "if" | "than"
                            )
                        || n <= 3
                            && speaker(key_at(&key_buf, phrase[0]))
                            && !resumes
                            && !(opens
                                || matches!(
                                    key_at(&key_buf, norm[at - 1]),
                                    "and" | "but" | "so" | "that" | "because" | "think" | "said"
                                )
                                || unfinished(tail)
                                    && matches!(
                                        key_at(&key_buf, norm[at - 1]),
                                        "maybe" | "then" | "now" | "perhaps" | "or" | "well"
                                    ))
                    {
                        continue;
                    }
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
                        | "the"
                        | "to"
                        | "and"
                        | "that"
                        | "if"
                        | "for"
                );
                // "Tomorrow and tomorrow and tomorrow" builds.
                let joins = |w: KeySpan| matches!(key_at(&key_buf, w), "and" | "or");
                if !pause && (joins(phrase[0]) || n <= 3 && joins(phrase[n - 1])) {
                    continue;
                }
                // "Send the send the draft", but "from time to time to see".
                let unfinished = i + n < keys.len()
                    && if pause {
                        dangling(tail)
                    } else {
                        determiner(tail)
                    };
                if !starter && !unfinished && ((!pause && n < 4) || (n == 2 && i + n == keys.len()))
                {
                    continue;
                }
                let first = std::mem::replace(&mut out[end - n], Cow::Borrowed(""));
                out.truncate(end - n);
                norm.truncate(end - n);
                // Preserve the casing at the insertion point after a false stop.
                if first.chars().all(char::is_alphabetic)
                    && starter
                    && (at == 0 || first.chars().all(char::is_lowercase))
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
    Line {
        buf: key_buf,
        words: out,
        keys: norm,
    }
}

pub(super) fn repair(raw: &str, rules: Rules) -> String {
    let thorough = rules.strength == CleanupStrength::Thorough;
    let one = |raw: &str| {
        let text = line(raw, rules);
        super::points::merge(text, thorough)
    };
    if !raw.contains('\n') {
        return one(raw);
    }
    let mut out = String::with_capacity(raw.len());
    for (idx, part) in raw.split('\n').enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        out.push_str(&one(part));
    }
    out
}
