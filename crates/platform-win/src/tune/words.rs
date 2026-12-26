//! From what a person said to a setting and a value, without a model.
//!
//! Every way to say a setting is a small bag of words from the table. All of
//! them have to be there, and what is left over has to be explained: by the
//! value ("off", "to 40", "a bit"), or as a word that says nothing. A word
//! that nobody can explain speaks against the match, so that "play dark mode
//! by the cure" is no setting. How-to questions never change anything.
use super::*;
use std::collections::HashMap;

/// What a word does in a sentence about settings.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Role {
    /// It names something.
    Word,
    /// Says nothing: "the", "please".
    Filler,
    /// Nearly nothing: "pc", "really".
    Light,
    /// "how", "what", "is": asks, and belongs to a way to say it at most.
    Ask,
    /// A plain verb: "turn", "set".
    Verb,
    On,
    /// On, unless another word says something else: "use", "want".
    MaybeOn,
    Off,
    Not,
    Never,
    Flip,
    Up,
    Down,
    Too,
    To,
    By,
    Little,
    Lot,
    Most,
    Least,
    /// The page was asked for and not a change.
    Page,
    Number(i32),
    /// So many minutes.
    Unit(i32),
    /// A second or a percent: said behind a number.
    Behind,
    /// `1920x1080`.
    Size,
}
#[derive(Clone, Debug)]
struct Tok {
    text: String,
    key: u32,
    role: Role,
}

fn role(word: &str) -> Role {
    use Role::*;
    match word {
        "the" | "a" | "an" | "my" | "our" | "your" | "this" | "that" | "these" | "those" | "it"
        | "its" | "i" | "me" | "you" | "we" | "us" | "please" | "just" | "now" | "of" | "in"
        | "at" | "for" | "from" | "with" | "and" | "as" | "so" | "then" | "hey" | "ok" | "okay"
        | "be" | "been" | "being" | "there" | "here" | "have" | "has" | "get" | "back"
        | "again" | "into" | "onto" | "ever" | "some" | "every" | "yes" | "right" | "will"
        | "would" | "could" | "should" | "shall" | "may" | "might" | "must" | "about" | "after"
        | "when" | "while" | "if" | "by itself" | "one" | "thing" | "things" | "stuff" | "or"
        | "but" => Filler,
        "pc" | "windows" | "really" | "always" | "all" | "today" | "tonight" | "instead"
        | "everywhere" | "myself" | "itself" | "own" | "still" | "also" | "too much" | "time"
        | "currently" | "right now" | "way" | "mode" | "feature" | "option" | "function"
        | "level" | "automatically" | "permanently" | "temporarily" | "quickly" | "something"
        | "over" | "completely" | "entirely" | "its own" | "already" | "actually" | "maybe" => {
            Light
        }
        "how" | "what" | "which" | "is" | "are" | "am" | "was" | "do" | "does" | "did" | "can"
        | "why" | "where" | "who" => Ask,
        "turn" | "switch" | "set" | "make" | "change" | "put" | "go" | "adjust" | "move"
        | "tell" | "run" | "try" | "let's" | "pick" | "choose" | "select" | "configure"
        | "check" | "keep" | "leave" | "take" => Verb,
        "on" | "enable" | "activate" | "show" | "allow" | "let" | "display" | "unhide"
        | "restore" | "bring" | "unblock" | "add" | "launch" => On,
        "use" | "want" | "need" | "give" | "start" | "open" | "using" => MaybeOn,
        "off" | "disable" | "deactivate" | "hide" | "remove" | "stop" | "kill" | "block"
        | "close" | "quit" | "end" | "exit" | "no" | "without" | "rid" | "cancel" | "prevent"
        | "forbid" | "avoid" => Off,
        "not" => Not,
        "never" => Never,
        "toggle" | "flip" => Flip,
        "up" | "raise" | "increase" | "more" | "higher" | "boost" | "bigger" | "larger"
        | "longer" | "stronger" | "increased" | "bump" | "later" => Up,
        "down" | "lower" | "reduce" | "decrease" | "less" | "smaller" | "shorter" | "weaker"
        | "fewer" | "sooner" | "drop" => Down,
        "too" => Too,
        "to" => To,
        "by" => By,
        "bit" | "little" | "slightly" | "tad" | "touch" | "notch" | "somewhat" => Little,
        "lot" | "much" | "significantly" | "considerably" => Lot,
        "max" | "maximum" | "highest" | "full" | "fully" | "most" | "fastest" | "largest"
        | "biggest" => Most,
        "min" | "minimum" | "lowest" | "slowest" | "smallest" | "least" => Least,
        "setting" | "settings" | "page" => Page,
        "minute" | "minutes" => Unit(1),
        "hour" | "hours" => Unit(60),
        "day" | "days" => Unit(24 * 60),
        "second" | "seconds" | "percent" | "lines" | "line" | "hertz" => Behind,
        _ => match word.parse::<i32>() {
            Ok(n) => Number(n),
            Err(_) if size(word).is_some() => Size,
            Err(_) => Word,
        },
    }
}
fn size(word: &str) -> Option<(u32, u32)> {
    let (w, h) = word.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}
/// The same thing under another name.
fn same(word: &str) -> &str {
    match word {
        "display" | "displays" | "monitor" | "monitors" | "screens" => "screen",
        "laptop" | "computer" | "machine" | "computers" | "notebook" => "pc",
        "mic" | "mics" => "microphone",
        "colour" | "colours" | "colors" | "coloured" => "color",
        "grey" => "gray",
        "centre" | "centered" | "centred" | "centring" => "center",
        "notif" | "notifs" | "alert" | "alerts" => "notification",
        "pictures" | "photo" | "image" | "images" | "pic" | "photos" => "picture",
        "background" => "background",
        "trackpad" => "touchpad",
        "cursor" => "pointer",
        "mins" | "minute" | "minutes" => "minutes",
        "hr" | "hrs" | "hour" | "hours" => "hours",
        "sec" | "secs" | "second" | "seconds" => "seconds",
        "hz" | "hertz" => "hertz",
        "%" | "percent" | "percentage" => "percent",
        "organise" => "organize",
        "synchronise" | "synchronize" => "sync",
        "bios" | "uefi" | "firmware" => "bios",
        "programs" | "program" | "application" | "applications" => "app",
        "reboot" => "restart",
        "aeroplane" | "flight" | "plane" => "airplane",
        "cellular" => "mobile",
        "picture" => "picture",
        "minimise" => "minimize",
        "maximise" => "maximize",
        "personalised" => "personalized",
        "dimmer" => "darker",
        "lighter" => "brighter",
        "quickly" => "fast",
        "speakers" => "speaker",
        "trash" => "bin",
        "deactivated" | "disabled" => "off",
        "enabled" | "activated" => "on",
        w => w,
    }
}
/// Two words that are one, or one that is two.
fn joined(a: &str, b: &str) -> Option<&'static str> {
    Some(match (a, b) {
        ("wi", "fi") => "wifi",
        ("blue", "tooth") => "bluetooth",
        ("air", "plane") => "airplane",
        ("task", "bar") => "taskbar",
        ("touch", "pad") | ("track", "pad") => "touchpad",
        ("hot", "spot") => "hotspot",
        ("wall", "paper") => "wallpaper",
        ("auto", "correct") => "autocorrect",
        ("auto", "play") => "autoplay",
        ("start", "up") => "startup",
        ("anti", "virus") => "antivirus",
        ("screen", "shot") => "screenshot",
        ("gray", "scale") => "grayscale",
        ("head", "phones") | ("ear", "phones") => "headphones",
        ("full", "hd") => "1920x1080",
        ("right", "now") => "now",
        _ => return None,
    })
}
fn halves(word: &str) -> Option<[&'static str; 2]> {
    Some(match word {
        "timezone" => ["time", "zone"],
        "screensaver" => ["screen", "saver"],
        "shutdown" => ["shut", "down"],
        "onscreen" => ["on", "screen"],
        "numlock" => ["num", "lock"],
        "logout" | "logoff" => ["log", "out"],
        "signout" => ["sign", "out"],
        "dont" | "don't" => ["do", "not"],
        "doesn't" => ["does", "not"],
        "can't" | "cannot" => ["can", "not"],
        "isn't" => ["is", "not"],
        "won't" => ["will", "not"],
        "i'm" => ["i", "am"],
        "what's" => ["what", "is"],
        "whats" => ["what", "is"],
        "how's" => ["how", "is"],
        "when's" => ["when", "is"],
        "it's" => ["it", "is"],
        "i'd" => ["i", "would"],
        "i've" => ["i", "have"],
        "let's" => ["let", "us"],
        _ => return None,
    })
}
fn number(word: &str) -> Option<i32> {
    const SMALL: [&str; 20] = [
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
    if let Some(n) = SMALL.iter().position(|w| *w == word) {
        return Some(n as i32);
    }
    let tens = TENS.iter().position(|w| *w == word)?;
    Some(tens as i32 * 10 + 20)
}
/// A resolution by the name it is sold under.
fn sold(word: &str) -> Option<&'static str> {
    Some(match word {
        "720p" => "1280x720",
        "1080p" | "fhd" => "1920x1080",
        "1440p" | "2k" | "qhd" => "2560x1440",
        "4k" | "2160p" | "uhd" => "3840x2160",
        "8k" => "7680x4320",
        _ => return None,
    })
}

/// The words as they are written, small and without signs.
fn split(text: &str) -> Vec<String> {
    let text = text.to_lowercase().replace(['’', '‘'], "'");
    let mut out: Vec<String> = vec![];
    let mut last = ' ';
    for c in text.chars() {
        // A point or a comma stays inside a number: 1.1.1.1.
        let inside = c == '\'' || c == '.' && last.is_ascii_digit();
        let digits = c.is_ascii_digit() != last.is_ascii_digit();
        match c {
            '%' => out.push("percent".into()),
            '×' => out.push("x".into()),
            _ if !c.is_alphanumeric() && !inside => {}
            _ if last.is_alphanumeric() || last == '\'' || last == '.' => {
                // `30m` is two words, and `1080p`, `4k` and `3d` are one.
                let run = out
                    .last_mut()
                    .filter(|_| !(digits && last.is_ascii_digit() && c == 'm'));
                match run {
                    Some(word) => word.push(c),
                    None => out.push(c.into()),
                }
            }
            _ => out.push(c.into()),
        }
        last = c;
    }
    let mut words = vec![];
    for word in out {
        let word = word.trim_end_matches(['.', '\'']);
        // `144hz`, `2h`, `10min`.
        let end = word.bytes().take_while(u8::is_ascii_digit).count();
        let behind = match &word[end..] {
            "h" | "hr" | "hrs" => "hours",
            "m" | "min" | "mins" => "minutes",
            "s" | "sec" => "seconds",
            "hz" => "hertz",
            _ => "",
        };
        if end > 0 && !behind.is_empty() {
            words.extend([word[..end].to_owned(), behind.to_owned()])
        } else if let Some(two) = halves(word) {
            words.extend(two.map(str::to_owned))
        } else if word == "m" && words.last().is_some_and(|w| w.parse::<i32>().is_ok()) {
            words.push("minutes".into())
        } else if !word.is_empty() {
            words.push(word.strip_suffix("'s").unwrap_or(word).to_owned())
        }
    }
    words
}
/// Known names for things, numbers as numbers, two words as one.
fn normal(text: &str) -> Vec<Tok> {
    let words = split(text);
    let mut out: Vec<String> = Vec::with_capacity(words.len());
    let mut i = 0;
    while i < words.len() {
        let word = words[i].as_str();
        let next = words.get(i + 1).map_or("", String::as_str);
        i += 1;
        if let Some(one) = joined(word, next) {
            out.push(one.into());
            i += 1;
        } else if let Some(size) = sold(word) {
            out.push(size.into())
        } else if let Some(n) = number(word) {
            // "one" is a number only where a unit or another number follows.
            let more = number(next).filter(|m| n >= 20 && *m < 10 && *m > 0);
            let n = n + more.unwrap_or(0);
            i += usize::from(more.is_some());
            let follows = words.get(i).map_or("", String::as_str);
            if follows == "hundred" {
                i += 1;
                let and = usize::from(words.get(i).is_some_and(|w| w == "and"));
                let rest = words.get(i + and).and_then(|w| number(w));
                let mut all = n * 100;
                if let Some(rest) = rest {
                    i += and + 1;
                    all += rest;
                    if let Some(m) = words.get(i).and_then(|w| number(w)).filter(|m| *m < 10) {
                        i += 1;
                        all += m
                    }
                }
                out.push(all.to_string())
            } else if n == 1 && !matches!(role(same(follows)), Role::Unit(_) | Role::Behind) {
                out.push("one".into())
            } else {
                out.push(n.to_string())
            }
        } else if word == "hundred" {
            out.push("100".into())
        } else {
            out.push(same(word).into())
        }
    }
    // 1920 by 1080, and 1920 x 1080.
    let mut at = 0;
    while at + 2 < out.len() {
        let side = |s: &String| s.parse::<u32>().is_ok_and(|n| n >= 480);
        if side(&out[at]) && matches!(out[at + 1].as_str(), "by" | "x") && side(&out[at + 2]) {
            let size = format!("{}x{}", out[at], out[at + 2]);
            out.splice(at..at + 3, [size]);
        }
        at += 1
    }
    out.into_iter()
        .map(|text| Tok {
            key: key(&stem(&text)),
            role: role(&text),
            text,
        })
        .collect()
}
/// The word without its ending. Table and speech go through the same.
fn stem(word: &str) -> String {
    let mut w = word;
    if w.len() > 4 && w.ends_with("ies") {
        return format!("{}y", &w[..w.len() - 3]);
    }
    if w.len() > 2 && w.ends_with('s') && !w.ends_with("ss") && !w.ends_with("us") {
        w = &w[..w.len() - 1]
    }
    fn cut<'a>(w: &'a str, end: &str) -> Option<&'a str> {
        let rest = w.strip_suffix(end).filter(|r| r.len() >= 3)?;
        // Only a word with a vowel had an ending: "ring" has none.
        if !rest.contains(['a', 'e', 'i', 'o', 'u', 'y']) {
            return None;
        }
        let mut last = rest.chars().rev();
        let (a, b) = (last.next()?, last.next()?);
        let double = a == b && !matches!(a, 'l' | 's' | 'e' | 'o');
        Some(if double {
            &rest[..rest.len() - a.len_utf8()]
        } else {
            rest
        })
    }
    let w = cut(w, "ing").or_else(|| cut(w, "ed")).unwrap_or(w);
    let w = if w.len() > 3 {
        w.strip_suffix('e').unwrap_or(w)
    } else {
        w
    };
    w.to_owned()
}
fn key(word: &str) -> u32 {
    word.bytes().fold(0x811c_9dc5, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

#[derive(Clone, Copy)]
struct Part {
    key: u32,
    /// "the" in the table may be missing in what was said.
    must: bool,
    asks: bool,
}
struct Phrase {
    row: u16,
    parts: Vec<Part>,
    /// Before which part a name stands.
    slot: Option<usize>,
    implied: Option<&'static str>,
    /// Meant as a question alone: "need restart" is also in "I need you to
    /// restart".
    question: bool,
}
struct Index {
    phrases: Vec<Phrase>,
    weight: HashMap<u32, f32>,
}
fn index() -> &'static Index {
    static INDEX: LazyLock<Index> = LazyLock::new(|| {
        let mut phrases = vec![];
        let mut seen: HashMap<u32, (u16, u16)> = HashMap::new();
        for (row, s) in rows().iter().enumerate() {
            let row = row as u16;
            for said in s.say.split('|') {
                let (said, implied) = said
                    .split_once('=')
                    .map_or((said, None), |(a, b)| (a, Some(b)));
                // `?` in front: only as a question.
                let (said, question) = said.strip_prefix('?').map_or((said, false), |s| (s, true));
                let (before, after) = said.split_once("{}").unwrap_or((said, ""));
                let slot = said.contains("{}");
                let mut parts = parts(before, question);
                let at = parts.len();
                parts.extend(self::parts(after, question));
                if slot && at > 0 {
                    // "Notifications from discord" and "of discord".
                    let small = matches!(
                        role(before.split(' ').rev().nth(1).unwrap_or("")),
                        Role::Filler | Role::To
                    );
                    parts[at - 1].must &= !small || at == 1
                }
                for p in &parts {
                    let e = seen.entry(p.key).or_insert((u16::MAX, 0));
                    if e.0 != row {
                        *e = (row, e.1 + 1)
                    }
                }
                phrases.push(Phrase {
                    row,
                    parts,
                    slot: slot.then_some(at),
                    implied,
                    question,
                })
            }
        }
        let rows = rows().len() as f32;
        // A word of one row says much, and one of thirty says little.
        let weight = seen
            .into_iter()
            .map(|(key, (_, n))| (key, (rows / f32::from(n)).ln().clamp(1., 5.)))
            .collect();
        Index { phrases, weight }
    });
    &INDEX
}
fn parts(text: &str, asks: bool) -> Vec<Part> {
    use Role::*;
    let mut all: Vec<_> = normal(text)
        .into_iter()
        .map(|t| Part {
            key: t.key,
            must: match t.role {
                Filler | Verb | On | MaybeOn | To | By => {
                    // Small words that make another sentence of it: "sleep"
                    // and "sleep after".
                    matches!(t.text.as_str(), "keep" | "check" | "when" | "need" | "add")
                }
                Ask => asks,
                _ => true,
            },
            asks: t.role == Ask,
        })
        .collect();
    // So does the last word, whatever it is: "shut down in".
    if let Some(last) = all.last_mut() {
        last.must = true
    }
    all
}
impl Phrase {
    /// A way to say it that has nothing but small words needs them all.
    fn strict(&self) -> bool {
        !self.parts.iter().any(|p| p.must)
    }
}

/// How the sentence is meant.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Mood {
    Order,
    /// About how it is now. Changes nothing.
    State,
    /// "What is dark mode": about the thing and not about this PC. Reads what
    /// is a number, and says nothing about a switch.
    Thing,
    /// Not for the settings at all.
    Nothing,
}
fn mood(toks: &[Tok], question: bool) -> Mood {
    let word = |i: usize| toks.get(i).map_or("", |t| t.text.as_str());
    let mut i = 0;
    loop {
        match word(i) {
            "hey" | "ok" | "okay" | "so" | "and" | "well" | "please" | "sable" | "hi" | "then" => {
                i += 1
            }
            "can" | "could" | "would" | "will" if word(i + 1) == "you" => i += 2,
            "tell" if word(i + 1) == "me" && word(i + 2) != "about" => {
                i += 2;
                if matches!(word(i), "the" | "my" | "if") {
                    return Mood::State;
                }
            }
            "do" if word(i + 1) == "you" && word(i + 2) == "know" => i += 3,
            "check" if matches!(word(i + 1), "if" | "whether") => return Mood::State,
            _ => break,
        }
    }
    match (word(i), word(i + 1)) {
        (
            "how",
            "much" | "many" | "long" | "full" | "bright" | "fast" | "big" | "loud" | "high" | "old"
            | "large" | "is" | "are" | "warm",
        ) => Mood::State,
        (
            "how" | "why" | "where" | "who" | "should" | "shall" | "explain" | "describe" | "teach"
            | "whose",
            _,
        ) => Mood::Nothing,
        ("could" | "can" | "may" | "would" | "must", "i" | "we" | "it") => Mood::Nothing,
        ("tell", "me") | ("show", "how") | ("if", _) => Mood::Nothing,
        ("show", "me") if matches!(word(i + 2), "how" | "where") => Mood::Nothing,
        ("what", "does" | "do" | "happens" | "if" | "would" | "will" | "can") => Mood::Nothing,
        ("what", "is" | "are") => match word(i + 2) {
            "the" | "my" | "on" | "in" => Mood::State,
            _ => Mood::Thing,
        },
        ("what" | "which" | "is" | "are" | "am" | "does" | "did" | "has" | "have", _) => {
            Mood::State
        }
        ("do", "i" | "we" | "my") => Mood::State,
        ("when", "does" | "do" | "will" | "is" | "did") => Mood::State,
        ("when", _) if question => Mood::State,
        ("can", _) => Mood::State,
        _ if question && !toks.iter().any(|t| t.role == Role::Verb) => Mood::State,
        _ => Mood::Order,
    }
}

/// What was said, and which words of it are spoken for.
struct Said<'a> {
    toks: &'a [Tok],
    used: Vec<bool>,
}
impl<'a> Said<'a> {
    fn free(&self) -> impl Iterator<Item = (usize, &'a Tok)> + use<'_, 'a> {
        self.toks.iter().enumerate().filter(|(i, _)| !self.used[*i])
    }
    fn has(&self, role: Role) -> bool {
        self.free().any(|(_, t)| t.role == role)
    }
    fn take(&mut self, f: impl Fn(Role) -> bool) {
        for (i, t) in self.toks.iter().enumerate() {
            self.used[i] |= f(t.role)
        }
    }
    /// The first free number, and whether "by" stands before it.
    fn number(&mut self) -> Option<(i32, Role)> {
        let (i, n) = self.free().find_map(|(i, t)| match t.role {
            Role::Number(n) => Some((i, n)),
            _ => None,
        })?;
        self.used[i] = true;
        if let Some(b) = self
            .used
            .get_mut(i + 1)
            .filter(|_| self.toks[i + 1].role == Role::Behind)
        {
            *b = true
        }
        let before = self.toks[..i]
            .iter()
            .rev()
            .find(|t| t.role != Role::Filler || t.text == "at")
            .map_or(
                Role::Filler,
                |t| if t.text == "at" { Role::To } else { t.role },
            );
        Some((n, before))
    }
    /// A time in minutes: "an hour and a half", "90 seconds", "two days".
    fn minutes(&mut self) -> Option<u32> {
        let mut all = 0.;
        let mut found = false;
        for i in 0..self.toks.len() {
            let by = match self.toks[i].role {
                Role::Unit(by) => f64::from(by),
                Role::Behind if self.toks[i].text == "seconds" => 1. / 60.,
                _ => continue,
            };
            if self.used[i] {
                continue;
            }
            self.used[i] = true;
            found = true;
            // "an hour": the number is the small word before it.
            let mut n = 1.;
            for j in (i.saturating_sub(3)..i).rev() {
                match self.toks[j].role {
                    Role::Number(m) if !self.used[j] => {
                        n = f64::from(m);
                        self.used[j] = true;
                        break;
                    }
                    _ if self.toks[j].text == "half" => {
                        n = 0.5;
                        self.used[j] = true;
                        break;
                    }
                    Role::Filler => {}
                    _ => break,
                }
            }
            all += n * by;
            if self.toks.get(i + 3).is_some_and(|t| t.text == "half")
                && self.toks[i + 1].text == "and"
            {
                self.used[i + 3] = true;
                all += by / 2.
            }
        }
        if found {
            return Some((all.round() as u32).max(1));
        }
        // "sleep after 30" can only mean minutes.
        self.number().map(|(n, _)| n.max(0) as u32)
    }
}
/// A choice by one of its names. The longest name that is there wins.
fn chosen(names: &'static str, said: &mut Said) -> Option<u8> {
    let mut best: Option<(usize, u8, Vec<usize>)> = None;
    for (n, option) in options(names).enumerate() {
        for name in option.split(',') {
            let name = normal(name);
            let mut at = vec![];
            for part in &name {
                let found = said
                    .free()
                    .find(|(i, t)| t.key == part.key && !at.contains(i));
                match found {
                    Some((i, _)) => at.push(i),
                    None => break,
                }
            }
            let whole = !name.is_empty() && at.len() == name.len();
            if whole && best.as_ref().is_none_or(|b| b.0 < name.len()) {
                best = Some((name.len(), n as u8, at))
            }
        }
    }
    let (_, n, at) = best?;
    at.into_iter().for_each(|i| said.used[i] = true);
    Some(n)
}
/// Which option goes by this very name.
fn option(names: &'static str, name: &str) -> Option<u8> {
    let at = |o: &str| o.split(',').any(|n| normal_text(n) == normal_text(name));
    options(names).position(at).map(|n| n as u8)
}
fn normal_text(s: &str) -> String {
    normal(s)
        .iter()
        .map(|t| t.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}
/// On, off or the other way round, from every such word together.
fn switched(said: &mut Said) -> Option<Value> {
    use Role::*;
    let flip = said.has(Flip);
    let off = said
        .free()
        .filter(|(_, t)| matches!(t.role, Off | Not | Never))
        .count();
    let on = said.has(On);
    let maybe = said.has(MaybeOn);
    said.take(|r| matches!(r, On | Off | Not | Never | Flip | MaybeOn | Verb));
    match (flip, off, on, maybe) {
        (true, ..) => Some(Value::Flip),
        // "do not hide" shows it.
        (_, n, ..) if n > 0 => Some(Value::On(n % 2 == 0)),
        (_, _, true, _) | (_, _, _, true) => Some(Value::On(true)),
        _ => None,
    }
}
/// The value for a row, out of the words its name left over.
fn value(
    s: &Setting,
    implied: Option<&'static str>,
    name: Option<String>,
    said: &mut Said,
) -> Option<Value> {
    use Role::*;
    let implied = implied.map(|v| v.trim_matches('"'));
    match s.kind {
        Kind::Fact => None,
        Kind::Action => {
            said.take(|r| matches!(r, Verb | On | MaybeOn));
            Some(Value::Do)
        }
        Kind::Switch | Kind::Awhile => {
            if s.kind == Kind::Awhile && implied != Some("off") {
                if let Some(n) = said.minutes() {
                    switched(said);
                    return Some(Value::Minutes(n));
                }
            }
            match (switched(said), implied) {
                (v, None) => v,
                (Some(Value::Flip), _) => Some(Value::Flip),
                (Some(Value::On(false)), Some(v)) => Some(Value::On(v == "off")),
                (_, Some(v)) => Some(Value::On(v != "off")),
            }
        }
        Kind::App => {
            let on = match (switched(said), implied) {
                (Some(Value::On(false)), Some("off")) => true,
                (Some(Value::On(false)), _) => false,
                (_, Some(v)) => v != "off",
                (Some(_), None) => true,
                (None, None) => return None,
            };
            Some(Value::App(name?, on))
        }
        Kind::Pick(names) => {
            let other = |n: u8| (options(names).count() == 2).then(|| u8::from(n == 0));
            let picked = chosen(names, said);
            let meant = implied.and_then(|v| option(names, v));
            match (picked, meant, switched(said)) {
                (Some(n), _, Some(Value::On(false))) if option(names, "off") != Some(n) => {
                    option(names, "off").or(other(n)).map(Value::Pick)
                }
                (Some(n), ..) => Some(Value::Pick(n)),
                (_, _, Some(Value::Flip)) => Some(Value::Flip),
                (_, Some(n), Some(Value::On(false))) => {
                    option(names, "off").or(other(n)).map(Value::Pick)
                }
                (_, Some(n), _) => Some(Value::Pick(n)),
                (_, _, Some(Value::On(on))) => {
                    option(names, if on { "on" } else { "off" }).map(Value::Pick)
                }
                _ => None,
            }
        }
        Kind::Level { lo, hi, step, .. } => {
            let (up, down) = (said.has(Up), said.has(Down));
            let most = said.has(Most);
            let least = said.has(Least);
            let way = match (up, down, implied) {
                (true, false, _) | (_, _, Some("+")) => 1,
                (false, true, _) | (_, _, Some("-")) => -1,
                _ => 0,
            };
            let (little, lot) = (said.has(Little), said.has(Lot));
            let half = said.free().find(|(_, t)| t.text == "half").map(|(i, _)| i);
            let number = said.number();
            said.take(|r| {
                matches!(
                    r,
                    Up | Down | Most | Least | Little | Lot | Too | To | By | Verb | Behind
                )
            });
            said.take(|r| matches!(r, MaybeOn));
            if let Some((n, before)) = number {
                let by = before == By || way != 0 && before != To;
                return Some(match (by, way) {
                    (true, -1) => Value::By(-n),
                    (true, _) => Value::By(n),
                    _ => Value::To(n),
                });
            }
            if let Some(i) = half {
                said.used[i] = true;
                return Some(Value::To(lo + (hi - lo) / 2));
            }
            // "All the way up" has its own word for the way.
            let end = said.toks.iter().any(|t| t.text == "way") && !lot;
            if let Some(n) = implied.and_then(|v| v.parse().ok()) {
                return Some(Value::To(n));
            }
            match way {
                _ if most => Some(Value::To(hi)),
                _ if least => Some(Value::To(lo)),
                0 => None,
                w if end => Some(Value::To(if w > 0 { hi } else { lo })),
                w if little => Some(Value::By(w * (step / 2).max(1))),
                w if lot => Some(Value::By(w * step * 3)),
                w => Some(Value::By(w * step)),
            }
        }
        Kind::Minutes { step } => {
            let never = said.has(Never) || said.has(Off);
            let way = i32::from(said.has(Up)) - i32::from(said.has(Down));
            let minutes = said.minutes();
            said.take(|r| {
                matches!(
                    r,
                    Never | Off | Not | Up | Down | Verb | To | By | Too | On | MaybeOn
                )
            });
            match (minutes, implied) {
                (Some(n), _) => Some(Value::Minutes(n)),
                (_, Some("+")) => Some(Value::By(step as i32)),
                (_, Some("-")) => Some(Value::By(-(step as i32))),
                (_, Some(_)) => Some(Value::Minutes(0)),
                _ if way != 0 => Some(Value::By(way * step as i32)),
                _ if never => Some(Value::Minutes(0)),
                _ => None,
            }
        }
        Kind::Name => {
            let name = name.or_else(|| {
                let (i, size) = said.free().find(|(_, t)| t.role == Size)?;
                let size = size.text.clone();
                said.used[i] = true;
                Some(size)
            });
            let name = name.or_else(|| implied.map(str::to_owned)).or_else(|| {
                let end = said.free().find(|(_, t)| matches!(t.role, Most))?.0;
                said.used[end] = true;
                Some("highest".into())
            });
            // "My wallpaper to sunset.jpg": what stands behind "to".
            let name = name.or_else(|| {
                let to = said.free().find(|(_, t)| t.role == To)?.0;
                let rest: Vec<_> = (to + 1..said.toks.len())
                    .filter(|i| !said.used[*i])
                    .collect();
                let name = plain(rest.iter().map(|i| &said.toks[*i]))?;
                rest.into_iter().for_each(|i| said.used[i] = true);
                Some(name)
            });
            said.take(|r| matches!(r, Verb | To | On | MaybeOn));
            name.map(Value::Name)
        }
    }
}
/// The words of a name, without small ones around it. None when nothing is
/// left, or more than a name has.
fn plain<'a>(toks: impl Iterator<Item = &'a Tok>) -> Option<String> {
    use Role::*;
    let small = |t: &&&Tok| matches!(t.role, Filler | To | Verb | On | Off | MaybeOn | Not | Ask);
    let toks: Vec<_> = toks.collect();
    let start = toks.iter().take_while(small).count();
    let end = toks.len()
        - toks[start..]
            .iter()
            .rev()
            .take_while(|t| matches!(t.role, Filler | On | Off))
            .count();
    let name = toks
        .get(start..end)
        .filter(|n| !n.is_empty() && n.len() <= 4)?;
    Some(
        name.iter()
            .map(|t| t.text.as_str())
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// Where a way to say it is in the words. Gives the words it takes, the name
/// in its slot, and how much of it was there.
fn at(
    p: &Phrase,
    toks: &[Tok],
    weight: &HashMap<u32, f32>,
) -> Option<(Vec<bool>, Option<String>, f32, bool)> {
    let mut used = vec![false; toks.len()];
    let (mut matched, mut asks) = (0., false);
    let strict = p.strict();
    let heavy = |part: &Part| {
        if part.must || strict {
            weight.get(&part.key).copied().unwrap_or(1.)
        } else {
            0.3
        }
    };
    let Some(slot) = p.slot else {
        for part in &p.parts {
            let found = toks
                .iter()
                .enumerate()
                .find(|(i, t)| !used[*i] && t.key == part.key);
            match found {
                Some((i, _)) => {
                    used[i] = true;
                    matched += heavy(part);
                    asks |= part.asks
                }
                None if part.must || strict => return None,
                None => {}
            }
        }
        return Some((used, None, matched, asks));
    };
    // With a name in it the order counts: "notifications from discord".
    let follow = |parts: &[Part], from: usize| -> Option<(usize, Vec<usize>)> {
        let (mut i, mut at) = (from, vec![]);
        for part in parts {
            let mut j = i;
            while toks
                .get(j)
                .is_some_and(|t| t.key != part.key && t.role == Role::Filler)
            {
                j += 1
            }
            if toks.get(j).is_some_and(|t| t.key == part.key) {
                at.push(j);
                i = j + 1
            } else if part.must {
                return None;
            }
        }
        (!at.is_empty()).then_some((i, at))
    };
    let (before, after) = p.parts.split_at(slot);
    let must = |parts: &[Part]| parts.iter().any(|p| p.must);
    let (start, mut taken) = if before.is_empty() {
        // The verbs in front are not the name: "turn off discord ...".
        use Role::*;
        let front =
            |t: &&Tok| matches!(t.role, Filler | Verb | On | Off | MaybeOn | Not | Ask | To);
        (toks.iter().take_while(front).count(), vec![])
    } else {
        let (end, at) =
            (0..toks.len()).find_map(|i| follow(before, i).filter(|(_, at)| at[0] == i))?;
        (end, at)
    };
    let end = if after.is_empty() {
        toks.len()
    } else {
        let (_, at) =
            (start + 1..toks.len()).find_map(|i| follow(after, i).filter(|(_, at)| at[0] == i))?;
        let end = at[0];
        taken.extend(at);
        end
    };
    if !must(before) && !must(after) {
        return None;
    }
    let name = plain(toks.get(start..end)?.iter())?;
    for i in taken {
        used[i] = true;
        let part = p.parts.iter().find(|p| p.key == toks[i].key)?;
        matched += heavy(part);
        asks |= part.asks
    }
    (start..end).for_each(|i| used[i] = true);
    Some((used, Some(name), matched, asks))
}

/// What nobody explained. Heavier the more it says.
fn weight_of(t: &Tok, weight: &HashMap<u32, f32>) -> f32 {
    use Role::*;
    match t.role {
        Filler | Ask | Page | To => 0.,
        Light => 0.3,
        Verb | By => 0.4,
        On | MaybeOn | Little | Lot | Behind | Too => 1.,
        Off | Up | Down | Most | Least | Never | Flip => 2.,
        Not | Number(_) | Unit(_) | Size => 3.5,
        Word if t.text == "screen" => 1.5,
        Word => weight.get(&t.key).map_or(5., |w| w.clamp(2., 5.)),
    }
}
/// Enough of the sentence has to be about the setting.
const ENOUGH: f32 = 0.62;
/// Two that are closer than this are both meant, as far as anyone can tell.
const CLOSE: f32 = 0.06;
/// Nobody names a setting with more words than this.
const LONGEST: usize = 25;

/// The settings these words are about, the best first. More than one only
/// when they are as good as each other. Nothing when nothing fits.
pub fn find(words: &str) -> Vec<Wish> {
    let toks = normal(words);
    if toks.is_empty() || toks.len() > LONGEST || points(&toks) {
        return vec![];
    }
    // Sable's own settings have a grammar of their own, but for the two
    // questions about it in the table.
    let own = toks.iter().any(|t| t.text == "sable");
    let mood = mood(&toks, words.trim_end().ends_with('?'));
    let index = index();
    let mut found: Vec<(Wish, f32)> = vec![];
    for p in &index.phrases {
        let Some((used, name, matched, asks)) = at(p, &toks, &index.weight) else {
            continue;
        };
        let s = &rows()[usize::from(p.row)];
        if mood == Mood::Nothing && !asks || p.question && mood == Mood::Order {
            continue;
        }
        let mut said = Said { toks: &toks, used };
        if own && said.free().any(|(_, t)| t.text == "sable") {
            continue;
        }
        if refused(&said) {
            continue;
        }
        let named = name.is_some();
        let page = said.has(Role::Page);
        let denied = said.has(Role::Not) || said.has(Role::Never);
        let value = value(s, p.implied, name, &mut said);
        let want = match (mood, s.kind, value) {
            (_, Kind::Fact, _) => Want::Read,
            (Mood::Order, _, Some(v)) if !page || s.kind == Kind::Action => Want::Be(v),
            (Mood::Order, ..) => Want::Unsaid,
            // "Is my PC up to date" looks, and opens nothing but a page.
            (_, Kind::Action, _) if s.back == Back::Opens => Want::Be(Value::Do),
            (_, Kind::Action, _) => continue,
            // "What is dark mode" is no question about this PC.
            (Mood::Thing, Kind::Switch | Kind::Awhile | Kind::App | Kind::Pick(_), _) if !asks => {
                continue
            }
            _ => Want::Read,
        };
        let rest: f32 = said.free().map(|(_, t)| weight_of(t, &index.weight)).sum();
        let mut score = matched / (matched + rest);
        if named {
            score *= 0.97
        }
        if want == Want::Unsaid {
            score *= 0.95
        }
        if score < ENOUGH {
            continue;
        }
        let rank = score + 0.012 * matched;
        let wish = Wish {
            setting: s,
            want,
            score,
            denied,
        };
        match found.iter_mut().find(|(w, _)| w.setting.id == s.id) {
            Some(old) if old.1 < rank => *old = (wish, rank),
            Some(_) => {}
            None => found.push((wish, rank)),
        }
    }
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    let best = found.first().map_or(0., |f| f.1);
    found.retain(|(_, rank)| best - rank < CLOSE);
    found.truncate(3);
    found.into_iter().map(|(w, _)| w).collect()
}
/// "Make this text bigger" is about what the person looks at. A setting would
/// change it in all of Windows. Only what there is one of on a desk is "this".
fn points(toks: &[Tok]) -> bool {
    const HERE: &[&str] = &[
        "pc",
        "windows",
        "screen",
        "device",
        "network",
        "wifi",
        "keyboard",
        "mouse",
        "touchpad",
        "microphone",
        "speaker",
        "headphones",
        "printer",
        "time",
    ];
    let this = |t: &Tok| matches!(t.text.as_str(), "this" | "these" | "those");
    toks.iter().enumerate().any(|(i, t)| {
        // "This main display".
        let mut next = toks[i + 1..].iter().take(2);
        this(t) && !next.any(|next| HERE.contains(&next.text.as_str()))
    })
}
/// "Do not turn on dark mode": what must not be done is not done, and its
/// opposite was not asked for either.
fn refused(said: &Said) -> bool {
    let Some((i, _)) = said.free().find(|(_, t)| t.role == Role::Not) else {
        return false;
    };
    let next = said.toks[i + 1..].iter().find(|t| t.role != Role::Filler);
    next.is_some_and(|t| {
        t.role == Role::Verb || matches!(t.text.as_str(), "enable" | "disable" | "activate")
    })
}

/// The two texts of an act back into a wish: what `Wish::said` wrote, or
/// what a model wrote in its own words.
pub fn resolve(name: &str, to: &str) -> Option<Wish> {
    let (name, to) = (name.trim(), to.trim());
    let named =
        setting(name).or_else(|| rows().iter().find(|s| s.title.eq_ignore_ascii_case(name)));
    let Some(s) = named else {
        // Its words may name a setting that the table calls otherwise. What a
        // device is called is no word of a sentence: "audio output" and
        // "speakers" are no "output speakers".
        if let ([one], false) = (&find(name)[..], matches!(to, "" | "?")) {
            if one.setting.kind == Kind::Name && one.want == Want::Unsaid {
                return resolve(one.setting.id, to);
            }
        }
        let mut both = find(&format!("{name} {to}"));
        if both.len() != 1 {
            both = find(name);
        }
        let [one] = &both[..] else { return None };
        return match (&one.want, to.is_empty()) {
            (Want::Unsaid, false) => resolve(one.setting.id, to),
            _ => Some(one.clone()),
        };
    };
    let want = match to {
        "" => Want::Unsaid,
        "?" => Want::Read,
        _ if s.kind == Kind::Fact => Want::Read,
        _ => match exactly(s, to).or_else(|| loosely(s, switched_to(to))) {
            Some(v) => Want::Be(v),
            None => match together(s, name, switched_to(to)) {
                Some(wish) => return Some(wish),
                None => Want::Unsaid,
            },
        },
    };
    Some(Wish {
        setting: s,
        want,
        score: 1.,
        denied: false,
    })
}
/// A value that is none of this setting, read as one sentence with its name:
/// "dark mode" and "on", "sleep" and "never". Every word has to be explained,
/// or "dark mode" and "aus" would turn it on. Where that is another setting,
/// it is one that goes back or asks.
fn together(s: &Setting, name: &str, to: &str) -> Option<Wish> {
    const WHOLE: f32 = 0.9;
    let found = find(&format!("{name} {to}"));
    let fits = |w: &&Wish| w.score > WHOLE && matches!(w.want, Want::Be(_));
    let same = found.iter().filter(fits).find(|w| w.setting.id == s.id);
    same.or_else(|| {
        let [one] = &found[..] else { return None };
        let s = one.setting;
        let mild = s.risk == Risk::Ask || s.risk == Risk::Free && s.back == Back::Undo;
        Some(one).filter(fits).filter(|_| mild)
    })
    .cloned()
}
/// On and off as a model writes them, that has heard them in another language.
fn switched_to(to: &str) -> &str {
    const ON: &[&str] = &[
        "true",
        "yes",
        "an",
        "ein",
        "ja",
        "aktiviert",
        "sí",
        "si",
        "activado",
        "encendido",
        "oui",
        "activé",
        "allumé",
        "sim",
        "ativado",
        "ligado",
        "sì",
        "acceso",
        "attivato",
        "włączone",
        "włączony",
        "вкл",
        "включено",
        "açık",
        "オン",
        "开",
        "打开",
        "켜기",
        "켜짐",
    ];
    const OFF: &[&str] = &[
        "false",
        "aus",
        "nein",
        "deaktiviert",
        "desactivado",
        "apagado",
        "non",
        "désactivé",
        "éteint",
        "não",
        "desativado",
        "desligado",
        "spento",
        "disattivato",
        "wyłączone",
        "wyłączony",
        "выкл",
        "выключено",
        "kapalı",
        "オフ",
        "关",
        "关闭",
        "끄기",
        "꺼짐",
    ];
    let small = to.to_lowercase();
    if ON.contains(&small.as_str()) {
        "on"
    } else if OFF.contains(&small.as_str()) {
        "off"
    } else {
        to
    }
}
/// As `say::exact` writes a value.
fn exactly(s: &Setting, to: &str) -> Option<Value> {
    let switch = |t: &str| match t {
        "on" => Some(Value::On(true)),
        "off" => Some(Value::On(false)),
        "other" => Some(Value::Flip),
        _ => None,
    };
    let minutes = |t: &str| match t {
        "never" => Some(0),
        _ => t.strip_suffix('m')?.parse().ok(),
    };
    match s.kind {
        Kind::Switch => switch(to),
        Kind::Awhile => switch(to).or_else(|| minutes(to).map(Value::Minutes)),
        Kind::Pick(names) => match to {
            "other" => Some(Value::Flip),
            _ => {
                let first = |o: &str| o.split(',').next() == Some(to);
                options(names).position(first).map(|n| Value::Pick(n as u8))
            }
        },
        Kind::Level { .. } | Kind::Minutes { .. } if to.starts_with(['+', '-']) => {
            to.parse().ok().map(Value::By)
        }
        Kind::Level { .. } => to.parse().ok().map(Value::To),
        Kind::Minutes { .. } => minutes(to).map(Value::Minutes),
        // A name is taken as it is: a file or a network has its own spelling.
        Kind::Name => Some(Value::Name(to.into())),
        Kind::App => {
            let (app, on) = to.rsplit_once(": ")?;
            match switch(on)? {
                Value::On(on) => Some(Value::App(app.into(), on)),
                _ => None,
            }
        }
        Kind::Action => (to == "do").then_some(Value::Do),
        Kind::Fact => None,
    }
}
/// A value in words of its own: "forty percent", "a bit more", "disabled".
fn loosely(s: &Setting, to: &str) -> Option<Value> {
    let toks = normal(to);
    let mut said = Said {
        used: vec![false; toks.len()],
        toks: &toks,
    };
    let name = match s.kind {
        Kind::App => plain(toks.iter().filter(|t| t.role == Role::Word)),
        _ => None,
    };
    let v = value(s, None, name, &mut said)?;
    // Nothing may be left that says something else.
    let rest: f32 = said
        .free()
        .map(|(_, t)| weight_of(t, &index().weight))
        .sum();
    (rest < 2. || s.kind == Kind::App).then_some(v)
}
/// The words of a way to say it, in any order.
#[cfg(test)]
pub fn bag(phrase: &str) -> Vec<u32> {
    let asks = phrase.starts_with('?');
    let all = parts(&phrase.replace("{}", " zebra "), asks);
    let mut keys: Vec<_> = all.iter().filter(|p| p.must).map(|p| p.key).collect();
    keys.sort();
    // A question and an order never meet.
    keys.push(u32::from(asks));
    keys
}
/// The words that name something, for the pages.
pub fn heads(text: &str) -> Vec<(u32, f32)> {
    let weight = &index().weight;
    normal(text)
        .iter()
        .filter(|t| {
            matches!(t.role, Role::Word | Role::Light) && t.text != "pc" && t.text != "windows"
        })
        .map(|t| (t.key, weight.get(&t.key).copied().unwrap_or(4.)))
        .collect()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    #[test]
    fn words_are_the_same_in_every_spelling() {
        let text = normal_text;
        assert_eq!(
            text("Turn the Wi-Fi off, please!"),
            "turn the wifi off please"
        );
        assert_eq!(text("don’t"), "do not");
        assert_eq!(
            text("144Hz 30m 40% 2h"),
            "144 hertz 30 minutes 40 percent 2 hours"
        );
        assert_eq!(text("twenty five, one hundred and forty four"), "25 144");
        assert_eq!(
            text("1920 by 1080, 1920x1080, 1080p"),
            "1920x1080 1920x1080 1920x1080"
        );
        assert_eq!(text("use 1.1.1.1 for dns."), "use 1.1.1.1 for dns");
        assert_eq!(text("grey monitor's colour"), "gray screen color");
        for (a, b) in [
            ("hiding", "hide"),
            ("snapping", "snap"),
            ("scrolling", "scroll"),
            ("sleeping", "sleep"),
            ("batteries", "battery"),
            ("icons", "icon"),
            ("combined", "combine"),
        ] {
            assert_eq!(stem(a), stem(b), "{a} {b}");
        }
        assert_ne!(stem("file"), stem("fill"));
    }
    #[test]
    fn a_value_comes_back_from_the_text_it_was_written_as() {
        for s in rows() {
            let all = match s.kind {
                Kind::Switch => vec![Value::On(true), Value::On(false), Value::Flip],
                Kind::Awhile => vec![Value::On(true), Value::Minutes(90)],
                Kind::Pick(names) => (0..options(names).count() as u8).map(Value::Pick).collect(),
                Kind::Level { lo, hi, .. } => {
                    vec![Value::To(lo), Value::To(hi), Value::By(5), Value::By(-5)]
                }
                Kind::Minutes { .. } => vec![Value::Minutes(0), Value::Minutes(45), Value::By(-15)],
                Kind::Name => vec![Value::Name("My Home: 5G".into())],
                Kind::App => vec![Value::App("Discord".into(), false)],
                Kind::Action => vec![Value::Do],
                Kind::Fact => vec![],
            };
            for v in all {
                let wish = Wish {
                    setting: s,
                    want: Want::Be(v),
                    score: 1.,
                    denied: false,
                };
                let (name, to) = wish.said();
                let back = resolve(&name, &to).unwrap();
                assert_eq!((back.setting.id, &back.want), (s.id, &wish.want), "{to}");
            }
        }
    }
    #[test]
    fn a_model_may_say_it_in_its_own_words() {
        let is = |name: &str, to: &str| {
            let w = resolve(name, to).unwrap_or_else(|| panic!("{name} {to}"));
            (w.setting.id, w.want)
        };
        let be = |v| Want::Be(v);
        assert_eq!(is("Dark mode", "dark"), ("dark_mode", be(Value::Pick(0))));
        assert_eq!(
            is("brightness", "40 percent"),
            ("brightness_panel", be(Value::To(40)))
        );
        assert_eq!(
            is("Bluetooth", "disabled"),
            ("bluetooth", be(Value::On(false)))
        );
        assert_eq!(
            is("sleep_time", "one hour"),
            ("sleep_time", be(Value::Minutes(60)))
        );
        // A value that does not fit is read together with the name.
        let dark = || ("dark_mode", be(Value::Pick(0)));
        let light = || ("dark_mode", be(Value::Pick(1)));
        for on in ["on", "On", "enabled", "true", "yes", "an", "オン"] {
            assert_eq!(is("dark mode", on), dark(), "{on}");
            assert_eq!(is("dark_mode", on), dark(), "{on}");
            assert_eq!(is("light mode", on), light(), "{on}");
        }
        for off in ["off", "disabled", "false", "aus", "выкл", "not on"] {
            assert_eq!(is("dark mode", off), light(), "{off}");
            assert_eq!(is("Dark mode", off), light(), "{off}");
            assert_eq!(is("Bluetooth", off).1, be(Value::On(false)), "{off}");
        }
        // A word that nobody explained may be the one that says off.
        for other in [
            "banana",
            "ausgeschaltet",
            "не надо",
            "no thanks later",
            "do not turn on",
            "on nicht",
            "on for Discord",
        ] {
            assert_eq!(is("Dark mode", other).1, Want::Unsaid, "{other}");
        }
        // What ends the work now is not done for a time it does not know.
        assert_eq!(
            is("shut_down", "in 10 minutes"),
            ("shut_down_later", be(Value::Minutes(10)))
        );
        for (name, to) in [
            ("restart", "at 5"),
            ("restart", "never"),
            ("shut_down", "tomorrow"),
            ("sign_out", "not"),
            ("lock", "off"),
            ("hibernate", "nie"),
        ] {
            assert_eq!(is(name, to), (name, Want::Unsaid), "{to}");
        }
        assert_eq!(is("sleep", "never"), ("sleep_time", be(Value::Minutes(0))));
        for (name, to) in [
            ("audio output", "speakers"),
            ("output device", "Speakers (USB)"),
        ] {
            assert_eq!(is(name, to), ("sound_output", be(Value::Name(to.into()))));
        }
        assert_eq!(is("Brightness", "banana").1, Want::Unsaid);
        assert!(resolve("the kitchen lights", "off").is_none());
    }
    #[test]
    fn this_is_no_setting() {
        for said in [
            "make this text bigger",
            "make this bigger",
            "turn off these notifications",
            "make this darker",
        ] {
            assert_eq!(find(said).len(), 0, "{said}");
        }
        for (said, id) in [
            ("make text bigger", "text_size"),
            ("make this screen brighter", "brightness_panel"),
            ("is this pc up to date", "windows_update"),
        ] {
            let found = find(said);
            assert_eq!(found.first().map(|w| w.setting.id), Some(id), "{said}");
        }
    }
}
