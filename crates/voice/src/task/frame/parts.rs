//! A request cut into its words and its parts, in one pass over the text.
//!
//! What is known of a part is only what its form says: that it begins with a
//! question, that there is a "not" in it, which apps it names. What it orders
//! is not read here. That is for the reader of words (`understand`) and for a
//! model.
use super::words::*;
use std::collections::HashSet;

/// Above this it is a letter and no request. A model gets no acts for it, and
/// so nothing here takes longer than it does for this much.
pub const LONGEST: usize = 4096;

#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    /// As it was written, in small letters.
    pub text: String,
    /// The same without accents.
    pub fold: String,
    /// The number of the quote it stands in, from one on.
    pub quote: usize,
    /// A comma, a colon or a full stop behind it.
    pub after: Option<char>,
    /// That sign is not in a quote, so a part ends here.
    ends: bool,
    /// No space before it.
    glued: bool,
    /// Written with a large letter.
    pub large: bool,
    /// Its letters in the text.
    pub from: usize,
    pub to: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Part {
    pub from: usize,
    pub to: usize,
    /// Its words without those in quotes and what people say around a request.
    pub words: Vec<String>,
    /// The same as one text.
    pub text: String,
    /// It wants to know something, or a text back.
    pub asks: bool,
    /// The same where it begins with a verb that can also mean to send:
    /// "write", "tell".
    pub writes: bool,
    /// It looks for something.
    pub seeks: bool,
    /// There is a "not" in it.
    pub no: bool,
    /// A "no" stands before the name of an app: "open Slack no Teams". That
    /// is a change of mind, and which of the two is meant is not known here.
    pub turned: bool,
    /// It stands behind an "and".
    pub joined: bool,
    /// It ends with a question mark, and is no "could you".
    mark: bool,
}
impl Part {
    /// Nothing but "hello" and "please".
    pub fn empty(&self) -> bool {
        self.words.is_empty()
    }
    pub fn says(&self, list: &[&str]) -> bool {
        says(&self.words, &self.text, list)
    }
    /// Whether it can order something.
    pub fn free(&self) -> bool {
        !self.no && !self.asks && !self.writes && !self.empty()
    }
}

/// Where something is named.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub from: usize,
    pub to: usize,
    pub part: usize,
    /// It stands in a text, and is not the whole of it.
    pub quoted: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Request {
    pub tokens: Vec<Token>,
    pub parts: Vec<Part>,
    /// The apps of this PC that are named, one for each time.
    pub apps: Vec<Place>,
}

fn closes(open: char, c: char) -> bool {
    match open {
        '“' => matches!(c, '”' | '"'),
        '„' => matches!(c, '“' | '”' | '"'),
        '«' => c == '»',
        '»' => c == '«',
        '‹' => c == '›',
        '›' => c == '‹',
        '「' => c == '」',
        '『' => c == '』',
        '《' => c == '》',
        '\'' | '‘' => matches!(c, '\'' | '’'),
        _ => c == open,
    }
}
fn word(c: Option<&char>) -> bool {
    c.is_some_and(|c| c.is_alphanumeric())
}
/// The number of the quote each letter stands in: 0 outside of one. The signs
/// themselves are `None`.
fn quotes(text: &[char]) -> Vec<Option<usize>> {
    // An apostrophe opens a quote only where something can close it. The last
    // place where that is so answers it for all before.
    let double = text.iter().rposition(|c| *c == '"').unwrap_or(0);
    let ends = |k: usize| closes('\'', text[k]) && !word(text.get(k + 1));
    let single = (0..text.len()).rev().find(|k| ends(*k)).unwrap_or(0);
    let mut out = Vec::with_capacity(text.len());
    let mut open = None;
    let mut count = 0;
    for (at, &c) in text.iter().enumerate() {
        let before = at.checked_sub(1).and_then(|k| text.get(k));
        let after = text.get(at + 1);
        if let Some(sign) = open {
            let inside = matches!(sign, '\'' | '‘') && word(after);
            if closes(sign, c) && !inside {
                open = None;
                out.push(None)
            } else {
                out.push(Some(count))
            }
            continue;
        }
        let opens = match c {
            // Without a second one after it, 27" is a length.
            '"' => !before.is_some_and(char::is_ascii_digit) || double > at,
            '“' | '”' | '„' | '«' | '»' | '‹' | '›' | '「' | '『' | '《' | '`' => true,
            '\'' | '‘' => !word(before) && word(after) && single > at + 1,
            _ => false,
        };
        if opens {
            open = Some(c);
            count += 1;
            out.push(None)
        } else {
            out.push(Some(0))
        }
    }
    out
}
/// A request without what stands in quotes. That is a text, a title or what
/// somebody else said, and orders nothing.
pub fn unquoted(said: &str) -> String {
    let text: Vec<char> = said.chars().collect();
    let quotes = quotes(&text);
    let keep = |(c, q): (&char, &Option<usize>)| match q {
        Some(0) => Some(*c),
        None => Some(' '),
        _ => None,
    };
    text.iter().zip(&quotes).filter_map(keep).collect()
}

/// A text cut into what has to be the same in both where one is held against
/// another. A sign that means something is a word of its own.
pub fn tokens(s: &str) -> Vec<Token> {
    let chars: Vec<char> = s.chars().collect();
    let quotes = quotes(&chars);
    let mut out: Vec<Token> = Vec::new();
    let mut raw = String::new();
    let mut glued = false;
    // Ends the word that was begun, before the letter `to`.
    let end = |raw: &mut String, glued: &mut bool, out: &mut Vec<Token>, to: usize| {
        if raw.is_empty() {
            return;
        }
        let from = to - raw.chars().count();
        let text = raw.to_lowercase();
        let fold = fold(&text).concat();
        out.push(Token {
            fold: if fold.is_empty() { text.clone() } else { fold },
            large: raw.starts_with(char::is_uppercase),
            text,
            quote: quotes[from].unwrap_or(0),
            after: None,
            ends: false,
            glued: *glued,
            from,
            to,
        });
        raw.clear();
        *glued = true
    };
    for (at, &c) in chars.iter().enumerate() {
        let before = at.checked_sub(1).and_then(|k| chars.get(k));
        let after = chars.get(at + 1);
        if quotes[at].is_none() {
            end(&mut raw, &mut glued, &mut out, at);
            glued = false;
            continue;
        }
        if c.is_alphanumeric() && !spaceless(c.encode_utf8(&mut [0; 4])) {
            raw.push(c);
            continue;
        }
        match c {
            '\'' | '’' if word(before) && word(after) => raw.push('\''),
            // In a number, an address or a name of a file.
            '.' | ',' | ':' | '/' | '@' | '_' if word(before) && word(after) => raw.push(c),
            c if mark(c) => raw.push(c),
            _ => {
                end(&mut raw, &mut glued, &mut out, at);
                match c {
                    '\n' => raw.push(c),
                    c if c.is_whitespace() || c.is_control() => {
                        glued = false;
                        continue;
                    }
                    // A minus, not a dash or a hyphen.
                    '-' if after.is_some_and(char::is_ascii_digit) && !word(before) => {
                        raw.push(c);
                        continue;
                    }
                    '.' | ',' | ';' | ':' | '!' | '?' | '…' | '。' | '、' | '，' | '！' | '？'
                    | '：' | '；' | '–' | '—' | '(' => {
                        if let Some(last) = out.last_mut() {
                            last.ends |= quotes[at] == Some(0);
                            // What asks is not lost behind what only parts.
                            if !matches!(last.after, Some('?' | '？')) {
                                last.after = Some(c)
                            }
                        }
                        glued = false;
                        continue;
                    }
                    '-' | ')' | '"' | '”' | '»' | '\'' | '’' | '‘' | '」' | '』' | '\u{fe0f}'
                    | '\u{200d}' => continue,
                    c => raw.push(c),
                }
                end(&mut raw, &mut glued, &mut out, at + 1)
            }
        }
    }
    end(&mut raw, &mut glued, &mut out, chars.len());
    // Sounds that a take can have, and nobody means.
    out.retain(|t| !matches!(t.text.as_str(), "um" | "uh" | "uhm" | "erm" | "äh" | "ähm"));
    out
}

impl Request {
    /// `apps` are the keys of those on this PC.
    pub fn read(said: &str, apps: Option<&HashSet<String>>) -> Self {
        let mut request = Self {
            tokens: tokens(said),
            ..Default::default()
        };
        request.cut();
        if let Some(apps) = apps {
            request.look_for(apps)
        }
        for n in 0..request.parts.len() {
            request.know(n)
        }
        request
    }

    fn cut(&mut self) {
        let mut from = 0;
        let mut joined = false;
        let script: Vec<&str> = patterns(JOINS).filter(|j| spaceless(j)).collect();
        for (at, t) in self.tokens.iter().enumerate() {
            // Where words need no space each letter is a word here.
            let letters = |j: &str| {
                let all = j.chars().count();
                let rest = self.tokens[at..].iter().take(all);
                rest.flat_map(|t| t.fold.chars()).eq(j.chars())
            };
            // "I" is no Polish "and".
            let joins = if t.quote != 0 || t.fold == "i" && t.large {
                0
            } else if spaceless(&t.fold) {
                let long = script.iter().find(|j| letters(j));
                long.map_or(0, |j| j.chars().count())
            } else {
                usize::from(patterns(JOINS).any(|j| j == t.fold))
            };
            if at < from || joins == 0 && !t.ends {
                continue;
            }
            let to = if joins > 0 { at } else { at + 1 };
            if to > from {
                self.parts.push(Part { from, to, joined, ..Default::default() });
                joined = false
            }
            joined |= joins > 0;
            from = at + joins.max(1)
        }
        if from < self.tokens.len() {
            let to = self.tokens.len();
            self.parts.push(Part { from, to, joined, ..Default::default() })
        }
    }

    /// Which apps are named, by their names or by how those sound in other
    /// letters.
    fn look_for(&mut self, apps: &HashSet<String>) {
        let mut sounds: Option<HashSet<String>> = None;
        for n in 0..self.parts.len() {
            let (mut at, end) = (self.parts[n].from, self.parts[n].to);
            while at < end {
                let most = end.min(at + 4);
                let named = |to: &usize| {
                    let key = crate::desktop::app_key(&self.joined(at, *to));
                    key.chars().count() > 2 && apps.contains(&key)
                };
                let exact = (at + 1..=most).rev().find(named);
                let word = &self.tokens[at].fold;
                let ending = || {
                    let ends = word.char_indices().rev().take(3).map(|(cut, _)| cut);
                    let mut ends = ends.filter(|cut| *cut > 3);
                    ends.any(|cut| apps.contains(&crate::desktop::app_key(&word[..cut])))
                };
                let heard = || {
                    let (to, word) = self.run(at)?;
                    let sound = sound(&word);
                    let all = sounds.get_or_insert_with(|| {
                        apps.iter().map(|a| super::words::sound(a)).filter(|s| s.len() > 2).collect()
                    });
                    let short = sound.len().saturating_sub(1);
                    (all.contains(&sound) || short > 2 && all.contains(&sound[..short]))
                        .then_some(to)
                };
                let to = exact.or_else(|| ending().then_some(at + 1)).or_else(heard);
                if let Some(to) = to {
                    let place = self.place(n, at, to);
                    self.apps.push(place)
                }
                at = to.unwrap_or(at + 1)
            }
        }
    }
    fn place(&self, part: usize, from: usize, to: usize) -> Place {
        let quote = self.tokens[from].quote;
        let same = |at: Option<usize>| {
            at.and_then(|at| self.tokens.get(at)).is_some_and(|t| t.quote == quote)
        };
        Place {
            from,
            to,
            part,
            quoted: quote != 0 && (same(from.checked_sub(1)) || same(Some(to))),
        }
    }
    fn joined(&self, from: usize, to: usize) -> String {
        self.tokens[from..to].iter().map(|t| t.fold.as_str()).collect()
    }
    /// A word in letters of another script from here on, and where it ends.
    /// Japanese and Korean ones are cut into their letters.
    fn run(&self, at: usize) -> Option<(usize, String)> {
        let first = &self.tokens[at];
        if !foreign(&first.fold) || at > 0 && first.glued && foreign(&self.tokens[at - 1].fold) {
            return None;
        }
        let rest = self.tokens[at + 1..].iter();
        let more = rest.take_while(|t| t.glued && spaceless(&t.fold) && foreign(&t.fold));
        let to = at + 1 + more.count();
        Some((to, self.joined(at, to)))
    }

    fn know(&mut self, n: usize) {
        let (from, to) = (self.parts[n].from, self.parts[n].to);
        let tokens = &self.tokens;
        let mut at: Vec<usize> = (from..to).filter(|k| tokens[*k].quote == 0).collect();
        let mut words: Vec<String> = at.iter().map(|k| tokens[*k].fold.clone()).collect();
        let mut polite = false;
        while let Some(n) = starts(&words, FILLERS).or_else(|| {
            let n = starts(&words, POLITE);
            polite |= n.is_some();
            n
        }) {
            words.drain(..n);
            at.drain(..n);
        }
        while words.last().is_some_and(|w| patterns(FILLERS).any(|f| f == w)) {
            words.pop();
            at.pop();
        }
        let mut text = String::from(" ");
        for (n, k) in at.iter().enumerate() {
            let together = tokens[*k].glued && n > 0 && at[n - 1] + 1 == *k;
            let script = |k: usize| spaceless(&tokens[k].fold);
            if n > 0 && !(together && (script(*k) || script(k - 1))) {
                text.push(' ')
            }
            text.push_str(&tokens[*k].fold)
        }
        text.push(' ');
        let mark = matches!(tokens[to - 1].after, Some('?' | '？'));
        let quoted = (from..to).any(|k| tokens[k].quote != 0);
        let mut part = Part {
            asks: asks(&words, &text)
                || (self.parts[..n].iter().all(Part::empty) || mark)
                    && starts(&words, WHEN).is_some()
                // "Read Discord and Slack".
                || self.parts[..n].last().is_some_and(|p| p.asks)
                    && (at.iter()).all(|k| self.apps.iter().any(|a| (a.from..a.to).contains(k))),
            writes: starts(&words, WRITES).is_some(),
            seeks: starts(&words, SEEKS).is_some(),
            mark: mark && !polite,
            words,
            text,
            ..self.parts[n].clone()
        };
        // "The word “Steam”" is not nothing.
        if quoted && part.words.is_empty() {
            part.words.push(String::new())
        }
        let begins = |k: usize| self.apps.iter().any(|a| a.from == k);
        (part.no, part.turned) = nots(&part, |n| at.get(n).is_some_and(|k| begins(*k)));
        self.parts[n] = part
    }

    /// Where one of these names stands. An ending behind it is no matter, and
    /// neither are the letters it is written in.
    pub fn places(&self, names: &[String]) -> Vec<Place> {
        let mut out = Vec::new();
        let names: Vec<String> = names.iter().map(|n| fold(n).concat()).collect();
        let keys: Vec<String> = names.iter().map(|n| crate::desktop::app_key(n)).collect();
        for (n, part) in self.parts.iter().enumerate() {
            for at in part.from..part.to {
                let mut whole = String::new();
                let mut found = None;
                for to in at + 1..=part.to.min(at + 5) {
                    whole.push_str(&self.tokens[to - 1].fold);
                    if !whole.is_empty() && keys.contains(&crate::desktop::app_key(&whole)) {
                        found = Some(to)
                    }
                }
                let word = &self.tokens[at].fold;
                let near = || names.iter().any(|n| inflected(word, n)).then_some(at + 1);
                let heard = || {
                    let (to, word) = self.run(at)?;
                    names.iter().any(|n| sounds_like(&word, n)).then_some(to)
                };
                if let Some(to) = found.or_else(near).or_else(heard) {
                    out.push(self.place(n, at, to))
                }
            }
            let inside = |name: &&String| spaceless(name) && part.text.contains(name.as_str());
            if out.iter().all(|p| p.part != n) && names.iter().any(|n| inside(&n)) {
                out.push(self.place(n, part.from, part.to))
            }
        }
        out
    }

    /// Whether they only want to know something, or a text. In doubt they do
    /// not, and then an answer says that nothing was done.
    pub fn only_asks(&self) -> bool {
        let article = |w: &String| patterns(ARTICLES).any(|a| a == w);
        let mut before = false;
        self.parts.iter().enumerate().all(|(n, p)| {
            let poem = p.words.get(1).is_some_and(|w| {
                let me = matches!(w.as_str(), "me" | "mir" | "moi" | "mi" | "mij" | "ten");
                me || article(w) || w.starts_with(|c: char| c.is_numeric())
            });
            // "The difference between cats and dogs", "how old are Tom and Anna
            // Smith": a word more of the same question or a name, and none
            // that could change something here.
            let more = || {
                let words = p.words.iter().filter(|w| !article(w)).count();
                let name = || self.tokens[p.from..p.to].iter().all(|t| t.large);
                (words < 2 || words < 4 && name())
                    && ![ON, OFF, UP, DOWN, MUTE, UNMUTE, IT].iter().any(|l| p.says(l))
                    && self.apps.iter().all(|a| a.part != n)
            };
            before = p.empty()
                || p.asks
                || p.seeks
                || self.apps.is_empty() && (p.mark || p.writes && poem)
                || before && more();
            before
        })
    }
}

/// Whether a part begins with a question. Where words need no space, a word
/// that asks is anywhere, and a verb that reads at one end.
fn asks(words: &[String], text: &str) -> bool {
    let ends = |p: &str| {
        let at = text.find(p);
        at.is_some_and(|at| at < 2 || text[at..].chars().count() < 9)
    };
    starts(words, ASKS).is_some()
        || starts(words, READS).is_some()
        || spaceless(text)
            && (patterns(ASKS).any(|p| spaceless(p) && text.contains(p))
                || patterns(READS).any(|p| spaceless(p) && ends(p)))
}
/// Whether there is a "not" in a part, and whether one of them only takes back
/// what stood before it. "Do not disturb" is a name.
fn nots(part: &Part, app: impl Fn(usize) -> bool) -> (bool, bool) {
    let mut text = part.text.clone();
    for name in patterns(NAMES_WITH_NO) {
        text = text.replace(&format!(" {name} "), " ")
    }
    let same = text == part.text;
    let words: Vec<String> = if same { part.words.clone() } else { fold(&text) };
    let (mut no, mut turned) = (false, false);
    for (n, word) in words.iter().enumerate() {
        if !patterns(NOT).any(|p| p == word) {
            continue;
        }
        let article = words.get(n + 1).is_some_and(|w| patterns(ARTICLES).any(|a| a == w));
        // Portuguese says "no" for "in the".
        let place = word == "no"
            && words.get(n + 1).is_some_and(|w| matches!(&**w, "pc" | "computador" | "windows"));
        if n > 0 && same && (app(n + 1) || article && app(n + 2)) || place {
            turned = true
        } else {
            no = true
        }
    }
    no |= spaceless(&text) && patterns(NOT).any(|p| spaceless(p) && text.contains(p));
    (no, turned)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(said: &str) -> Request {
        let apps = ["discord", "steam", "spotify", "slack", "msteams"];
        Request::read(said, Some(&apps.map(str::to_owned).into()))
    }

    #[test]
    fn a_request_is_cut_where_one_thing_ends() {
        for (said, parts, apps) in [
            ("quit discord steam and spotify", 2, 3),
            ("tell Anna I will pay, and quit Steam", 2, 1),
            ("закрой discord steam и spotify", 2, 3),
            ("Discordを閉じて、ダークモード", 2, 1),
            ("zamknij Discorda i Steama", 2, 2),
            ("quit it", 1, 0),
            ("디스코드 열어줘", 1, 1),
            ("write “quit Steam, now” to Anna", 1, 1),
        ] {
            let r = read(said);
            assert_eq!((r.parts.len(), r.apps.len()), (parts, apps), "{said}: {r:?}");
        }
        assert!(read("write “quit Steam, now” to Anna").apps[0].quoted);
        assert!(!read("quit “Steam”").apps[0].quoted);
    }

    #[test]
    fn a_question_and_a_no_are_known_by_their_words() {
        for said in [
            "what does Discord say",
            "can you tell me what time it is",
            "how do I mute Discord and why",
            "wie spät ist es",
            "write a poem about the sea and rain",
            "what is the difference between cats and dogs",
            "Is it late?",
            "voiko kissa syödä juustoa?",
            "hello, thanks",
            "Discordはどうやって閉じるの",
        ] {
            assert!(read(said).only_asks(), "{said}");
        }
        for said in [
            "what time is it and mute",
            "look up the weather and send it to Anna",
            "quit Discord",
            "can you quit Discord?",
            "voitko sulkea Discordin?",
            "tell Anna that I am late",
            "write hello to Anna in Slack",
            "order a pizza",
            "what is that, close it",
        ] {
            assert!(!read(said).only_asks(), "{said}");
        }
        for (said, no) in [
            ("don't quit Steam", true),
            ("under no circumstances quit Steam", true),
            ("schließ Steam nicht", true),
            ("не закрывай Steam", true),
            ("不能关闭Steam", true),
            ("turn on do not disturb", false),
            ("don't turn on do not disturb", true),
            ("open Slack no Teams", false),
            ("toca jazz no Spotify", false),
            ("quit Steam", false),
        ] {
            assert_eq!(read(said).parts[0].no, no, "{said}");
        }
    }
}
