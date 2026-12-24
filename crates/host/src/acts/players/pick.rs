//! Which name of a player somebody means, found on this PC and without a
//! model. What they said was heard by a machine, so it is held against the
//! names by its letters and by its sound: "jim" is the list "Gym".
//!
//! Sure is only what has the same words, or words of the same sound, in the
//! same order. What may be left over of a title stands on a short list: who
//! sings along, and that it was remastered. Everything else that comes close
//! is asked about, the best first, and what does not is not there: nobody
//! guesses. A song in the wrong list stays there, and one question costs less.
//! So the sound is only good enough to play something: what is kept has the
//! same words.

/// From here on two names that differ are so close that one can be the other
/// misheard, as a part of their letters.
const NEAR: f32 = 0.82;
/// How much of a longer title has to be said for it to be meant.
const PART: f32 = 0.3;
/// The most that anybody is asked about at once.
const MOST: usize = 3;
/// So many rows further down, a song of the same name by somebody else is not
/// what most people want to hear by it: players show the known one first.
const FURTHER: usize = 3;
/// Up to here two names have the same words, and behind it the same sound.
const WORDS: u8 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fit {
    One(usize),
    /// Several are it, or none surely is and these come close.
    Few(Vec<usize>),
    None,
}
/// A song or an album as a player shows it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tune<'a> {
    pub title: &'a str,
    /// Empty where the player does not say.
    pub by: &'a str,
}

// ---- Words ----

type Words = Vec<String>;

/// Adds a letter in small, and says whether it is one. `bare` leaves out what
/// stands on a letter in Europe and by Arabic and Hebrew ones, where people
/// type a name without it. In India, Thailand and Japan such a sign makes
/// another word, and it stays.
fn letter(c: char, bare: bool, out: &mut String) -> bool {
    if c.is_ascii() {
        out.extend(c.is_ascii_alphanumeric().then(|| c.to_ascii_lowercase()));
        return c.is_ascii_alphanumeric();
    }
    let mark = matches!(c as u32, 0x300..=0x36F | 0x591..=0x5C7 | 0x64B..=0x65F | 0x670);
    let sign = matches!(c as u32, 0x900..=0x963 | 0x966..=0x96F | 0x971..=0xDFF
        | 0xE00..=0xE2E | 0xE30..=0xE3E | 0xE40..=0xE4E | 0xE50..=0xE59 | 0xE80..=0xFFF);
    let folds = matches!(c as u32, 0..0x900 | 0x1E00..=0x1FFF | 0xFF00..=0xFF5E);
    match c {
        _ if mark && bare => {}
        // Most people write it so, and nobody hears a difference in that.
        'ё' | 'Ё' => out.push('е'),
        'ß' if bare => out.push_str("ss"),
        'æ' | 'Æ' if bare => out.push_str("ae"),
        'œ' | 'Œ' if bare => out.push_str("oe"),
        'ø' | 'Ø' if bare => out.push('o'),
        'ł' | 'Ł' if bare => out.push('l'),
        'đ' | 'Đ' if bare => out.push('d'),
        'ı' if bare => out.push('i'),
        _ if bare && folds && c.is_alphanumeric() => {
            out.push_str(search::fold(c.encode_utf8(&mut [0; 4])).as_str())
        }
        _ if mark || sign || c.is_alphanumeric() => out.extend(c.to_lowercase()),
        _ => return false,
    }
    true
}
fn split(text: &str, bare: bool) -> Words {
    let apostrophe = |c: char| matches!(c, '\'' | '’');
    let mut out = vec![String::new()];
    let mut before = ' ';
    // One that has opened a quote ends it, and stands for no letter.
    let mut quoted = false;
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        let next = rest.peek().copied().unwrap_or(' ');
        let word = out.last_mut().expect("never empty");
        if apostrophe(c) {
            let ahead: Vec<char> = rest.clone().take(2).collect();
            if word.is_empty() {
                quoted = true
            } else if matches!(ahead[..], ['n' | 'N', then] if apostrophe(then)) {
                // "Rock’n’Roll"
                out.extend(["and".to_owned(), String::new()]);
                rest.nth(1);
            } else if !next.is_alphanumeric() {
                // "Runnin’" is "running".
                if !quoted && word.len() > 3 && word.ends_with("in") {
                    word.push('g')
                }
                quoted = false
            }
        } else if c == ',' && before.is_ascii_digit() && thousands(rest.clone()) {
            // "10,000" is one number.
        } else if !letter(c, bare, word) {
            quoted |= c == '‘';
            let number = || rest.clone().find(|c| !c.is_whitespace());
            if c == '.' && word == "no" && number().is_some_and(|c| c.is_ascii_digit()) {
                *word = "number".into()
            }
            let said = match c {
                '&' => "and",
                '+' if before == ' ' && next == ' ' => "and",
                // "Parts 6-9" is said with a "to".
                '-' | '–' | '—' if before.is_ascii_digit() && next.is_ascii_digit() => "to",
                _ => "",
            };
            out.push(said.into());
            out.push(String::new())
        }
        before = c
    }
    out.retain(|w| !w.is_empty());
    digits(out.into_iter().map(as_said).collect())
}
/// Whether three digits come next, and no more of them.
fn thousands(rest: impl Iterator<Item = char>) -> bool {
    let ahead: Vec<bool> = rest.take(4).map(|c| c.is_ascii_digit()).collect();
    ahead.len() > 2 && ahead[..3] == [true; 3] && ahead.get(3) != Some(&true)
}
/// A word as it is said, whichever way it is written.
fn as_said(word: String) -> String {
    /// In England these have an "ou". Of "mourning" and "amour" nobody drops
    /// it, so they stand here one by one.
    const OUR: [&str; 28] = [
        "arbour",
        "ardour",
        "armour",
        "behaviour",
        "candour",
        "clamour",
        "colour",
        "demeanour",
        "endeavour",
        "favour",
        "fervour",
        "flavour",
        "glamour",
        "honour",
        "humour",
        "labour",
        "neighbour",
        "odour",
        "parlour",
        "rancour",
        "rigour",
        "rumour",
        "saviour",
        "savour",
        "splendour",
        "tumour",
        "vapour",
        "vigour",
    ];
    match word.as_str() {
        "pt" => return "part".into(),
        "vol" => return "volume".into(),
        "n" => return "and".into(),
        "ft" | "featuring" => return "feat".into(),
        "mom" | "mam" => return "mum".into(),
        "mr" => return "mister".into(),
        "ok" => return "okay".into(),
        "xmas" => return "christmas".into(),
        _ => {}
    }
    match OUR.iter().any(|w| word.contains(w)) {
        true => word.replace("our", "or"),
        false => word,
    }
}
/// Numbers are heard as words or as digits: "ninety nine" is 99, "twenty
/// twenty five" the year, "ten thousand" 10,000 and "eighties" 80s.
fn digits(words: Words) -> Words {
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
    const TENS: [(&str, &str); 8] = [
        ("twenty", "twenties"),
        ("thirty", "thirties"),
        ("forty", "forties"),
        ("fifty", "fifties"),
        ("sixty", "sixties"),
        ("seventy", "seventies"),
        ("eighty", "eighties"),
        ("ninety", "nineties"),
    ];
    let is = |at: usize, what: &str| words.get(at).is_some_and(|w| w == what);
    // Up to 99, and how many words that took.
    let number = |at: usize| -> Option<(usize, usize)> {
        let word = words.get(at)?;
        if let Some(n) = SMALL.iter().position(|w| w == word) {
            return Some((n, 1));
        }
        let ten = TENS.iter().position(|(w, _)| w == word)? * 10 + 20;
        let one = words.get(at + 1);
        let one = one.and_then(|w| SMALL[..10].iter().position(|s| s == w));
        Some(match one {
            Some(one) if one > 0 => (ten + one, 2),
            _ => (ten, 1),
        })
    };
    // What stands behind a hundred or a thousand: "and one", "twenty five".
    let more = |at: usize, read: &dyn Fn(usize) -> Option<(usize, usize)>| {
        let and = usize::from(is(at, "and"));
        let rest = read(at + and).filter(|(n, _)| *n > 0);
        rest.map_or((0, 0), |(n, took)| (n, took + and))
    };
    // The same up to 999, and "nineteen hundred".
    let hundreds = |at: usize| -> Option<(usize, usize)> {
        let (n, took) = number(at)?;
        if n == 0 || !is(at + took, "hundred") {
            return Some((n, took));
        }
        let (rest, more) = more(at + took + 1, &number);
        Some((n * 100 + rest, took + 1 + more))
    };
    let thousands = |at: usize| -> Option<(usize, usize)> {
        // "10 thousand" has its digits already.
        let written = || {
            let n = words.get(at)?.parse().ok()?;
            let of = is(at + 1, "thousand") || is(at + 1, "million");
            (of && (1..1000).contains(&n)).then_some((n, 1))
        };
        let (n, took) = hundreds(at).or_else(written)?;
        if n == 0 || !is(at + took, "thousand") {
            return Some((n, took));
        }
        let (rest, more) = more(at + took + 1, &hundreds);
        Some((n * 1000 + rest, took + 1 + more))
    };
    let mut out = vec![];
    let mut at = 0;
    while at < words.len() {
        let year = number(at).filter(|(n, _)| *n > 9);
        let year = year.and_then(|(n, took)| {
            let (m, more) = number(at + took).filter(|(m, _)| *m > 9)?;
            Some((format!("{n}{m}"), took + more))
        });
        if let Some((year, took)) = year {
            at += took;
            out.push(year);
            continue;
        }
        let Some((mut n, took)) = thousands(at) else {
            let decade = TENS.iter().position(|(_, w)| *w == words[at]);
            out.push(decade.map_or(words[at].clone(), |t| format!("{}s", t * 10 + 20)));
            at += 1;
            continue;
        };
        at += took;
        if n > 0 && is(at, "million") {
            let (rest, took) = more(at + 1, &thousands);
            n = n * 1_000_000 + rest;
            at += 1 + took
        }
        out.push(n.to_string())
    }
    out
}
/// Words twice: as they are written, and without the signs on their letters.
#[derive(Clone, Debug)]
struct Text {
    exact: Words,
    bare: Words,
}
impl Text {
    fn of(text: &str) -> Self {
        Self {
            exact: split(text, false),
            bare: split(text, true),
        }
    }
    fn map(&self, change: impl Fn(&[String]) -> Words) -> Self {
        Self {
            exact: change(&self.exact),
            bare: change(&self.bare),
        }
    }
}
/// The letters without the gaps between words, which machines set as they
/// like. Between two numbers it stays: "1+1" is not 11.
fn joined(words: &[String]) -> String {
    let mut out = String::new();
    for word in words {
        let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
        if digit(out.chars().last()) && digit(word.chars().next()) {
            out.push(' ')
        }
        out.push_str(word)
    }
    out
}
/// Without the words people put round the name of a list or of a band, while
/// something is left.
fn core(all: &[String]) -> Words {
    let without = |all: Words, around: &[&str]| {
        let kept = |w: &&String| !around.contains(&w.as_str());
        let rest: Words = all.iter().filter(kept).cloned().collect();
        if rest.is_empty() {
            all
        } else {
            rest
        }
    };
    let small = ["my", "the", "a", "some", "called", "named", "please"];
    let kinds = [
        "playlist",
        "playlists",
        "list",
        "lists",
        "song",
        "songs",
        "music",
    ];
    without(without(all.to_vec(), &small), &kinds)
}
/// Without a "the" in front, which people add and drop as they like.
fn without_the(all: &[String]) -> Words {
    match all {
        [the, rest @ ..] if the == "the" && !rest.is_empty() => rest.to_vec(),
        all => all.to_vec(),
    }
}

// ---- Alike ----

/// How a word sounds, as exactly as its letters tell: blew and blue, gym and
/// jim, road and rode. Letters that are read in two ways stay as they are, so
/// that "get" is not "jet" and "now" not "know". What makes a vowel long or
/// short counts: "feel" is not "fell", and "holy" not "holly".
fn sound(word: &str) -> String {
    let vowel = |c: char| "aeiouyAEIOUV".contains(c);
    let mut word = word.to_owned();
    for (written, heard) in [
        ("igh", "I"),
        ("ph", "f"),
        ("ck", "k"),
        ("ch", "C"),
        ("qu", "kw"),
        ("wh", "w"),
        ("wr", "r"),
        ("rh", "r"),
        ("x", "ks"),
        ("ai", "A"),
        ("ay", "A"),
        ("oa", "O"),
        ("ew", "U"),
        ("ue", "U"),
        ("ee", "E"),
        ("oo", "V"),
    ] {
        word = word.replace(written, heard)
    }
    // "Know" is not "now", though it sounds like "no".
    if let Some(rest) = word.strip_prefix("kn").filter(|r| !r.starts_with("ow")) {
        word = format!("n{rest}")
    }
    let mut letters: Vec<char> = word.chars().collect();
    let n = letters.len();
    if n > 3 && letters[n - 1] == 'e' && !vowel(letters[n - 2]) {
        let before = letters[..n - 2].iter().filter(|c| vowel(**c)).count();
        // An "e" at the end of a short word makes its vowel long.
        if before == 1 && vowel(letters[n - 3]) && letters[n - 3] != 'y' {
            letters[n - 3] = letters[n - 3].to_ascii_uppercase()
        }
        // What stands before it is still read as before an "e".
        letters[n - 2] = match letters[n - 2] {
            'c' => 'S',
            'g' => 'j',
            's' => 'z',
            c => c,
        };
        letters.pop();
    }
    let mut out = String::new();
    for (i, &c) in letters.iter().enumerate() {
        let next = letters.get(i + 1).copied().unwrap_or(' ');
        let before = i.checked_sub(1).map_or(' ', |i| letters[i]);
        let heard = match c {
            'c' if matches!(next, 'e' | 'i' | 'y') => 'S',
            'c' | 'q' => 'k',
            'g' if next == 'y' || i > 0 && matches!(next, 'e' | 'i') => 'j',
            's' if vowel(before) && vowel(next) => 'z',
            'y' if i > 0 => 'i',
            c => c,
        };
        // Two of a kind between vowels make the first of those short.
        let short = !vowel(c) && vowel(next) && i > 1 && vowel(letters[i - 2]);
        if !out.ends_with(heard) || short {
            out.push(heard)
        }
    }
    out
}
fn sounds(a: &str, b: &str) -> bool {
    let word = |w: &str| w.len() > 2 && w.bytes().all(|b| b.is_ascii_lowercase());
    a == b || word(a) && word(b) && sound(a) == sound(b)
}
/// Whether two titles are apart by a vowel that is long in one of them and
/// short in the other: "The Way I Fell" is not "the way i feel" misheard, but
/// another title. In a long word it is more likely misspelled.
fn other_vowels(a: &[String], b: &[String]) -> bool {
    let flat = |w: &str| {
        let mut all: Vec<char> = w.chars().collect();
        all.dedup();
        all
    };
    let other = |(a, b): (&String, &String)| {
        let short = (3..7).contains(&a.len()) && (3..7).contains(&b.len());
        a != b && short && flat(a) == flat(b) && !sounds(a, b)
    };
    a.len() == b.len() && a.iter().zip(b).any(other)
}
/// Whether two names are the same, and how surely: the less, the surer.
fn equal(a: &Text, b: &Text) -> Option<u8> {
    if a.bare.is_empty() || b.bare.is_empty() {
        return None;
    }
    if a.exact == b.exact {
        return Some(0);
    }
    if joined(&a.exact) == joined(&b.exact) {
        return Some(1);
    }
    // Who leaves the signs away means the name with them. With others on it,
    // it is another word.
    let bare = a.exact == a.bare || b.exact == b.bare;
    if bare && joined(&a.bare) == joined(&b.bare) {
        return Some(2);
    }
    let each = |(a, b): (&String, &String)| sounds(a, b);
    let same = a.bare.len() == b.bare.len() && a.bare.iter().zip(&b.bare).all(each);
    (same && bare).then_some(3)
}
/// A rough key of how a word sounds, only for what is asked about.
fn rough(word: &str) -> String {
    let word = match word.strip_suffix('e') {
        Some(rest) if word.len() > 3 => rest,
        _ => word,
    };
    let mut word = word.to_owned();
    for (written, heard) in [
        ("ph", "f"),
        ("ck", "k"),
        ("ght", "t"),
        ("gh", "g"),
        ("wr", "r"),
        ("kn", "n"),
        ("aw", "a"),
        ("ew", "e"),
        ("ow", "o"),
    ] {
        word = word.replace(written, heard)
    }
    let letters: Vec<char> = word.chars().collect();
    let mut out = String::new();
    for (i, &c) in letters.iter().enumerate() {
        let soft = matches!(letters.get(i + 1), Some('e' | 'i' | 'y'));
        let heard = match c {
            'g' if soft => 'j',
            'c' if soft => 's',
            'c' | 'q' => 'k',
            'z' => 's',
            'a' | 'e' | 'i' | 'o' | 'u' | 'y' => '*',
            'h' if i > 0 => continue,
            c => c,
        };
        if !out.ends_with(heard) {
            out.push(heard)
        }
    }
    out
}
/// How many letters have to change to make one word the other.
fn apart(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for j in 0..b.len() {
            let above = row[j + 1];
            row[j + 1] = (corner + usize::from(x != b[j]))
                .min(row[j] + 1)
                .min(above + 1);
            corner = above
        }
    }
    row[b.len()]
}
fn count(words: &[String]) -> usize {
    words.iter().map(|w| w.chars().count()).sum()
}
/// Whether a name has these words in it, in their order.
fn holds(name: &[String], words: &[String]) -> bool {
    let mut rest = name.iter();
    let in_order = words.iter().all(|w| rest.any(|n| sounds(n, w)));
    let all = joined(words);
    let run = |from: usize| (from + 1..=name.len()).any(|to| joined(&name[from..to]) == all);
    in_order || (0..name.len()).any(run)
}
/// How close a name comes that is not surely the one, or none where it does
/// not. A name with all of the words in it goes before the others. `long`:
/// however much more there is of it.
fn close(said: &[String], name: &[String], long: bool) -> Option<f32> {
    if said.is_empty() || name.is_empty() {
        return None;
    }
    let (n, m) = (count(said) as f32, count(name) as f32);
    let part = n.min(m) / n.max(m);
    if n <= m && holds(name, said) && (long || part >= PART) {
        return Some(0.9 + 0.1 * part);
    }
    if m <= n && holds(said, name) && part >= 0.5 {
        return Some(0.7 + 0.1 * part);
    }
    let (a, b) = (joined(said), joined(name));
    // Too far apart to be worth counting.
    if part < NEAR - 0.1 {
        return None;
    }
    let same = 1. - apart(&a, &b) as f32 / a.chars().count().max(b.chars().count()) as f32;
    let word = |(a, b): (&String, &String)| a == b || a.len() > 2 && rough(a) == rough(b);
    let alike = said.len() == name.len() && said.iter().zip(name).all(word);
    (same >= NEAR || alike).then_some(0.6 + 0.1 * same)
}
/// The best of what comes close, for a question.
fn few(mut all: Vec<(f32, usize)>) -> Fit {
    // Beside one that has all the words, one that lacks some is no answer.
    if all.iter().any(|(fit, _)| *fit >= 0.9) {
        all.retain(|(fit, _)| *fit >= 0.9)
    }
    // Those that fit alike stay in the order of the player.
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    all.truncate(MOST);
    match all.is_empty() {
        true => Fit::None,
        false => Fit::Few(all.into_iter().map(|(_, i)| i).collect()),
    }
}

// ---- Lists and bands ----

/// Those that are the same as what was said, the surest alone. `most` is the
/// least sure that will do.
fn surest(said: &Text, all: &[Text], most: u8) -> Vec<usize> {
    let bare = said.map(core);
    let equal = |a: &Text, b: &Text| equal(a, b).filter(|n| *n <= most);
    let sure = |name: &Text| {
        let whole = equal(said, name).map(|n| n * 2);
        whole.or_else(|| equal(&bare, &name.map(core)).map(|n| n * 2 + 1))
    };
    let sure: Vec<Option<u8>> = all.iter().map(sure).collect();
    let best = sure.iter().flatten().min();
    let is = |i: &usize| best.is_some() && sure[*i].as_ref() == best;
    (0..all.len()).filter(is).collect()
}
/// "The office one" without its last word, which is a number only in the name
/// of a list that has it.
fn the_one(said: &str) -> Option<&str> {
    let said = said.trim();
    let at = said.len().checked_sub(4)?;
    let (rest, one) = (said.get(..at)?, said.get(at..)?);
    let first = rest.split_whitespace().next()?.to_lowercase();
    let of = matches!(first.as_str(), "the" | "my" | "that");
    (of && one.eq_ignore_ascii_case(" one")).then_some(rest)
}
/// `begins`: the only one with all the words that begins with them is it as
/// well. `keeps`: something goes in there and stays.
fn one(said: &str, all: &[&str], begins: bool, keeps: bool) -> Fit {
    let most = if keeps { WORDS } else { u8::MAX };
    let names: Vec<Text> = all.iter().map(|n| Text::of(n)).collect();
    let rest = the_one(said).map(Text::of);
    let mut said = Text::of(said);
    let mut sure = surest(&said, &names, most);
    // "The workout one" is no "Workout 2".
    let mut first = begins;
    if let (true, Some(rest)) = (sure.is_empty(), rest) {
        sure = surest(&rest, &names, most);
        (said, first) = (rest, false)
    }
    match sure.as_slice() {
        [] => {}
        [one] => return Fit::One(*one),
        _ => return Fit::Few(sure.into_iter().take(MOST).collect()),
    }
    if first && !said.bare.is_empty() {
        // By their letters and not by their sound, and with the signs on them
        // where some were said.
        let signs = said.exact != said.bare;
        let of = |text: &Text| core(if signs { &text.exact } else { &text.bare });
        let (said, names) = (of(&said), names.iter().map(of));
        let names: Vec<Words> = names.collect();
        let all = joined(&said);
        let first = |name: &Words| (1..=name.len()).any(|to| joined(&name[..to]) == all);
        let each = |name: &Words| said.iter().all(|w| name.contains(w));
        let mut have = (0..names.len()).filter(|i| each(&names[*i]) || first(&names[*i]));
        if let (Some(i), None) = (have.next(), have.next()) {
            if first(&names[i]) {
                return Fit::One(i);
            }
        }
    }
    let said = core(&said.bare);
    let names: Vec<Words> = names.iter().map(|n| core(&n.bare)).collect();
    let fits = |(i, name): (usize, &Words)| Some((close(&said, name, begins)?, i));
    few(names.iter().enumerate().filter_map(fits).collect())
}
/// A playlist by what somebody calls it. "My gym playlist" is surely "Gym
/// 2025" as well, where that is the only one with the word and begins with it:
/// "rock" is a kind of music, and no name for "Lovers Rock".
pub fn name(said: &str, all: &[&str]) -> Fit {
    one(said, all, true, false)
}
/// A band, or a part of a window, by its whole name.
pub fn whole_name(said: &str, all: &[&str]) -> Fit {
    one(said, all, false, false)
}
/// The playlist that gets a song. `whole`: these are all there are.
pub fn name_to_keep(said: &str, all: &[&str], whole: bool) -> Fit {
    one(said, all, whole, true)
}

// ---- Songs ----

/// Words behind a title that make it another recording, and that people say
/// before it as well: "the live version of".
const VERSIONS: &[&str] = &[
    "live",
    "vivo",
    "remix",
    "remixed",
    "mix",
    "rework",
    "bootleg",
    "mashup",
    "medley",
    "acoustic",
    "akustik",
    "acoustique",
    "acustico",
    "acustica",
    "unplugged",
    "stripped",
    "session",
    "sessions",
    "instrumental",
    "karaoke",
    "cover",
    "tribute",
    "demo",
    "slowed",
    "sped",
    "nightcore",
    "reverb",
    "8d",
    "extended",
    "orchestral",
    "lullaby",
    "acapella",
    "cappella",
    "rerecorded",
];
fn version(word: &str) -> bool {
    VERSIONS.contains(&word)
}
/// The same in the name of who made it, where it is no part of a band's name.
fn makes_copies(word: &str) -> bool {
    matches!(word, "karaoke" | "tribute" | "lullaby" | "nightcore" | "8d")
}
/// "Live version" is "live".
fn settled(all: &[String]) -> Words {
    let is = |i: &usize| all[*i] == "version" && *i > 0 && version(&all[*i - 1]);
    let kept = (0..all.len()).filter(|i| !is(i));
    kept.map(|i| all[i].clone()).collect()
}
/// What somebody can have meant by the words, and how sure that is.
struct Meaning {
    text: Text,
    /// Good enough to play it. A title can begin like "a song for you".
    plays: bool,
    /// The words as they are.
    said: bool,
}
/// The title as the words are, without "the song called", and with the version
/// behind it.
fn meanings(said: &str) -> Vec<Meaning> {
    /// A song is not called "for you" by somebody who says "the song for you".
    const GOES_ON: [&str; 10] = [
        "for", "of", "from", "with", "about", "that", "to", "in", "by", "on",
    ];
    /// The rest, and whether these words can only have stood before a title.
    fn cut(all: &[String]) -> (&[String], bool) {
        let (mut rest, mut skipped) = (all, [false; 3]);
        for (at, skips) in [
            &["the", "a"][..],
            &["song", "track", "album"],
            &["called", "named"],
        ]
        .iter()
        .enumerate()
        {
            if let [first, after @ ..] = rest {
                if skips.contains(&first.as_str()) && !after.is_empty() {
                    (rest, skipped[at]) = (after, true)
                }
            }
        }
        let the = skipped[0] && all[0] == "the";
        let goes_on = GOES_ON.contains(&rest.first().map_or("", String::as_str));
        let only = skipped[2] || the && !goes_on;
        // "The" alone belongs to the title.
        match skipped[1] {
            true => (rest, only),
            false => (all, true),
        }
    }
    let said = Text::of(said).map(settled);
    let bare = |all: &[String]| match cut(all).0 {
        [before @ .., last] if last == "please" && !before.is_empty() => before.to_vec(),
        rest => rest.to_vec(),
    };
    let turned = |all: &[String]| {
        let from = usize::from(all.first().is_some_and(|w| w == "the" || w == "a"));
        // "The live version of", and "the Kito remix of" as well.
        let of = all.iter().position(|w| w == "of").unwrap_or(0);
        if of <= from || of + 1 == all.len() || !version(&all[of - 1]) {
            return all.to_vec();
        }
        [&all[of + 1..], &all[from..of]].concat()
    };
    let mut all = vec![Meaning {
        text: said.clone(),
        plays: true,
        said: true,
    }];
    for (text, plays) in [
        (said.map(bare), cut(&said.bare).1),
        (said.map(turned), true),
    ] {
        if !all.iter().any(|a| a.text.bare == text.bare) {
            all.push(Meaning {
                text,
                plays,
                said: false,
            })
        }
    }
    all
}
/// Whether what stands behind a title changes nothing of the song.
fn changes_nothing(words: &[String]) -> bool {
    let year = |w: &str| w.len() == 4 && (w.starts_with("19") || w.starts_with("20"));
    let again = |w: &str| w.starts_with("remaster");
    let around = |w: &str| matches!(w, "version" | "edition" | "digital" | "digitally" | "super");
    let is = |w: &String| again(w) || year(w) || around(w) || *w == "deluxe" || *w == "explicit";
    words.first().is_some_and(|w| w == "feat")
        || words == ["album", "version"]
        || words == ["original", "mix"]
        || words.iter().all(is)
            && words
                .iter()
                .any(|w| again(w) || matches!(w.as_str(), "deluxe" | "explicit"))
}
/// A title as it is written, and what of it makes the song: without "(feat.
/// Kito)" and "- 2011 Remaster", and with "(Live)".
struct Title {
    whole: Text,
    kept: Text,
    /// Who sings along, where the title says it.
    along: Vec<String>,
}
fn title(text: &str) -> Title {
    const PARTS: [&str; 13] = [
        "(",
        ")",
        "[",
        "]",
        "（",
        "）",
        " - ",
        " – ",
        " — ",
        " feat. ",
        " feat ",
        " ft. ",
        " featuring ",
    ];
    // Each part from its sign on. In front of the first there has to be a name.
    let small = text.to_ascii_lowercase();
    let mut cuts: Vec<usize> = PARTS
        .iter()
        .flat_map(|p| small.match_indices(p).map(|(at, _)| at))
        .filter(|at| !split(&text[..*at], true).is_empty())
        .collect();
    cuts.sort();
    cuts.dedup();
    let first = cuts.first().copied().unwrap_or(text.len());
    let (mut kept, mut along) = (text[..first].to_owned(), vec![]);
    for (i, from) in cuts.iter().enumerate() {
        let part = &text[*from..cuts.get(i + 1).copied().unwrap_or(text.len())];
        let words = split(part, true);
        if !changes_nothing(&words) {
            kept.push(' ');
            kept.push_str(part)
        } else if words.first().is_some_and(|w| w == "feat") {
            let names = part.trim_start_matches(|c: char| !c.is_alphanumeric());
            let names = names.split_once([' ', '.']).map_or("", |(_, names)| names);
            along.push(names.to_owned())
        }
    }
    Title {
        whole: Text::of(text).map(settled),
        kept: Text::of(&kept).map(settled),
        along,
    }
}
/// What of a title stands outside of brackets, and what a player leaves to
/// them or puts behind a dash. A dash can be a part of the title as well, so
/// it only counts where a version is told behind it.
fn in_brackets(text: &str) -> Vec<(String, bool)> {
    let mut all = vec![(String::new(), false)];
    let mut deep = 0usize;
    for c in text.chars() {
        let now = match c {
            '(' | '[' | '（' => deep + 1,
            ')' | ']' | '）' => deep.saturating_sub(1),
            _ => deep,
        };
        if now != deep {
            deep = now;
            all.push((String::new(), deep > 0))
        } else if let Some((part, _)) = all.last_mut() {
            part.push(c)
        }
    }
    let mut out = vec![];
    for (part, within) in all {
        let mut rest = part.as_str();
        let mut behind = within;
        while let Some(at) = [" - ", " – ", " — "]
            .iter()
            .filter_map(|d| rest.find(d))
            .min()
        {
            out.push((rest[..at].to_owned(), behind));
            let dash = rest[at..].chars().nth(1).map_or(1, char::len_utf8);
            rest = &rest[at + dash + 2..];
            let tells = |w: &String| version(w) || matches!(w.as_str(), "version" | "edit");
            behind = within || split(rest, true).iter().any(tells)
        }
        out.push((rest.to_owned(), behind))
    }
    out
}
/// Whether the words are the title but for what stands in brackets there. Some
/// of that can have been said: "blue harbour live" is "(Live at the Pier)".
fn all_but_brackets(said: &Text, title: &str) -> bool {
    let parts = in_brackets(title);
    let outside = |(part, within): &(String, bool)| (!within).then(|| part.clone());
    let plain: Vec<String> = parts.iter().filter_map(outside).collect();
    let plain = Text::of(&plain.join(" ")).map(settled);
    if plain.bare.is_empty() {
        return false;
    }
    let copies = |(part, within): &(String, bool)| {
        let of = |w: &String| makes_copies(w) && !said.bare.contains(w);
        *within && split(part, true).iter().any(of)
    };
    if parts.iter().any(copies) {
        return false;
    }
    if equal(said, &plain).is_some() {
        return true;
    }
    // With signs on them they are held against the signs of the title.
    let bare = said.exact == said.bare;
    let words = if bare { &said.bare } else { &said.exact };
    // How many of the words can be used up by here.
    let mut there = vec![false; words.len() + 1];
    there[0] = true;
    for (part, within) in &parts {
        for word in settled(&split(part, bare)) {
            let mut next: Vec<bool> = there.iter().map(|t| *t && *within).collect();
            for (at, said) in words.iter().enumerate() {
                next[at + 1] |= there[at] && sounds(said, &word)
            }
            there = next
        }
    }
    there[words.len()]
}
/// The names in a line of artists behind the line as it is.
fn people(by: &str) -> Vec<Text> {
    let parts = by.split([',', '&', '/', ';', '、']);
    let parts = parts.flat_map(|p| p.split(" feat"));
    let parts = parts
        .flat_map(|p| p.split(" and "))
        .flat_map(|p| p.split(" x "));
    let texts = std::iter::once(by).chain(parts);
    let texts = texts.map(|name| Text::of(name).map(core));
    texts.filter(|name| !name.bare.is_empty()).collect()
}
/// The same with those who sing along.
fn everybody(by: &str, along: &[String]) -> Vec<Text> {
    let along = along.iter().flat_map(|line| people(line));
    people(by).into_iter().chain(along).collect()
}
#[derive(Clone, Copy, PartialEq)]
enum Whose {
    Theirs,
    /// By somebody whose name comes close, or nobody says by whom.
    Perhaps,
    Others,
}
/// `most` is the least sure that a name may be.
fn whose(said: Option<&str>, tune: &Tune, along: &[String], most: u8) -> Whose {
    let Some(said) = said.filter(|s| !split(s, true).is_empty()) else {
        return Whose::Theirs;
    };
    if tune.by.is_empty() {
        return Whose::Perhaps;
    }
    let (said, line) = (people(said), people(tune.by));
    let along: Vec<Text> = along.iter().flat_map(|line| people(line)).collect();
    let same = |a: &Text, b: &Text| equal(a, b).is_some_and(|n| n <= most);
    // The line, the first in it, and a full name further on. One word there
    // can be a part of the name of a band: "Earth, Wind & Rain".
    let named = |a: &Text| {
        let stands = |(at, b): (usize, &Text)| (at < 2 || b.bare.len() > 1) && same(a, b);
        line.iter().enumerate().any(stands) || along.iter().any(|b| same(a, b))
    };
    let is = |a: &Text| line.iter().chain(&along).any(|b| same(a, b));
    if named(&said[0]) || said.len() > 2 && said[1..].iter().all(is) {
        return Whose::Theirs;
    }
    let near =
        |b: &Text| equal(&said[0], b).is_some() || close(&said[0].bare, &b.bare, false).is_some();
    match line.iter().chain(&along).any(near) {
        true => Whose::Perhaps,
        false => Whose::Others,
    }
}

/// A song or an album by its title, to hear or to see it.
pub fn tune(said: &str, by: Option<&str>, all: &[Tune]) -> Fit {
    of_all(said, by, all, false)
}
/// The same for what goes into a list and stays there: of two of one name the
/// person says which, wherever they stand.
pub fn tune_to_keep(said: &str, by: Option<&str>, all: &[Tune]) -> Fit {
    of_all(said, by, all, true)
}
/// All of them are looked at before one is taken: the right one can stand
/// below others that begin like it.
fn of_all(said: &str, by: Option<&str>, all: &[Tune], keeps: bool) -> Fit {
    let said = meanings(said);
    let most = if keeps { WORDS } else { u8::MAX };
    let mut sure: Vec<(u8, usize)> = vec![];
    let mut near: Vec<(f32, usize)> = vec![];
    // Good enough to play, where it is the only one left.
    let mut plays: Vec<usize> = vec![];
    for (i, tune) in all.iter().enumerate() {
        let title = title(tune.title);
        let whose = whose(by, tune, &title.along, most);
        if whose == Whose::Others {
            continue;
        }
        // Who asks for them by their name means them.
        let copies = by.is_none() && split(tune.by, true).iter().any(|w| makes_copies(w));
        let theirs = whose == Whose::Theirs && !copies;
        let whole = [&title.whole, &title.kept];
        let short = whole.map(|t| t.map(without_the));
        // Each way it is the same, the surest first, and whether that will do.
        let same = said.iter().filter_map(|m| {
            let bare = m.text.map(without_the);
            let as_it_is = whole.iter().filter_map(|t| Some(equal(&m.text, t)? * 4));
            let without = short.iter().filter_map(|t| Some(equal(&bare, t)? * 4 + 1));
            let is = as_it_is.chain(without).min()?;
            // The words as they are go before what they can mean as well.
            let will_do = if keeps { m.said } else { m.plays };
            Some((!(will_do && is / 4 <= most), is + 2 * u8::from(!m.said)))
        });
        match same.min() {
            Some((false, is)) if theirs => sure.push((is, i)),
            Some(_) => near.push((0.95, i)),
            None => {
                let close = |t: &Text| {
                    let other = |m: &&Meaning| !other_vowels(&m.text.bare, &t.bare);
                    let fits = said.iter().filter(other);
                    let fits = fits.filter_map(|m| close(&m.text.bare, &t.bare, false));
                    fits.reduce(f32::max)
                };
                let fit = close(&title.whole).into_iter().chain(close(&title.kept));
                let mut fit = fit.reduce(f32::max);
                let is = |m: &Meaning| m.plays && all_but_brackets(&m.text, tune.title);
                if !keeps && theirs && said.iter().any(is) {
                    plays.push(i);
                    fit = Some(fit.unwrap_or_default().max(0.9))
                }
                near.extend(fit.map(|fit| (fit, i)))
            }
        }
    }
    let Some(best) = sure.iter().map(|(is, _)| *is).min() else {
        // The same song on another album is no other answer.
        let mut each: Vec<(f32, usize)> = vec![];
        for (fit, i) in near {
            if !each.iter().any(|(_, k)| very_same(all[*k], all[i])) {
                each.push((fit, i))
            }
        }
        return match few(each) {
            Fit::Few(one) if one.len() == 1 && plays.contains(&one[0]) => Fit::One(one[0]),
            fit => fit,
        };
    };
    let mut songs: Vec<usize> = vec![];
    for (_, i) in sure.into_iter().filter(|(is, _)| *is == best) {
        if !songs.iter().any(|k| very_same(all[*k], all[i])) {
            songs.push(i)
        }
    }
    let first = songs[0];
    if songs[1..].iter().all(|i| !keeps && *i >= first + FURTHER) {
        return Fit::One(first);
    }
    Fit::Few(songs.into_iter().take(MOST).collect())
}
/// By its letters: in two places of a player nothing was heard.
fn same_words(a: &Text, b: &Text) -> bool {
    equal(a, b).is_some_and(|is| is <= WORDS)
}
/// Whether somebody has a part in both, or nobody says who made one of them.
fn by_the_same(a: Tune, b: Tune) -> bool {
    let p = everybody(a.by, &title(a.title).along);
    let q = everybody(b.by, &title(b.title).along);
    let known = |name: &Text| q.iter().any(|n| same_words(name, n));
    p.is_empty() || q.is_empty() || p.iter().any(known)
}
fn one_song(a: Tune, b: Tune) -> bool {
    same_words(&title(a.title).kept, &title(b.title).kept) && by_the_same(a, b)
}
/// A title without its brackets, and without what stands behind a dash.
fn plain(text: &str) -> Text {
    const BEHIND: [&str; 7] = [
        " - ",
        " – ",
        " — ",
        " feat. ",
        " feat ",
        " ft. ",
        " featuring ",
    ];
    let mut deep = 0usize;
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '(' | '[' | '（' => deep += 1,
            ')' | ']' | '）' => deep = deep.saturating_sub(1),
            c if deep == 0 => out.push(c),
            _ => {}
        }
    }
    let small = out.to_ascii_lowercase();
    let ends = BEHIND.iter().filter_map(|b| small.find(b));
    let end = ends.filter(|at| !split(&out[..*at], true).is_empty()).min();
    let short = Text::of(&out[..end.unwrap_or(out.len())]);
    if short.bare.is_empty() {
        return Text::of(text);
    }
    short.map(without_the)
}
/// Whether one can be the other in another writing, or another recording of
/// it: the same title but for brackets and dashes, by the same people.
pub fn may_be(a: Tune, b: Tune) -> bool {
    same_words(&plain(a.title), &plain(b.title)) && by_the_same(a, b)
}
/// Whether both are written alike, title and artist, but for capitals and the
/// kind of an apostrophe.
pub fn written_alike(a: Tune, b: Tune) -> bool {
    let plain = |text: &str| {
        let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
        words.join(" ").replace('’', "'")
    };
    plain(a.title) == plain(b.title) && plain(a.by) == plain(b.by)
}
/// Whether two titles by somebody are the same song, as a player writes them
/// in two places. Where one of them does not say by whom, the title decides.
pub fn same(a: Tune, b: Tune) -> bool {
    one_song(a, b)
}
/// The same where it has to be certain: a title by nobody is not one by
/// somebody.
pub fn very_same(a: Tune, b: Tune) -> bool {
    a.by.trim().is_empty() == b.by.trim().is_empty() && one_song(a, b)
}
/// Whether an artist is among those who made something.
pub fn is_by(name: &str, by: &str) -> bool {
    let name = Text::of(name).map(core);
    people(by).iter().any(|by| equal(&name, by).is_some())
}
/// Whether the words are about a list and no song: "my gym playlist", and "my
/// focus list".
pub fn is_list(said: &str) -> bool {
    let words = split(said, true);
    let theirs = match &words[..] {
        [my, _, .., list] => matches!((my.as_str(), list.as_str()), ("my" | "the", "list")),
        _ => false,
    };
    let is = |w: &String| matches!(w.as_str(), "playlist" | "playlists");
    theirs || words.iter().any(is)
}

#[cfg(test)]
mod requests;
#[cfg(test)]
mod tests {
    use super::*;

    /// What is taken without a question.
    fn sure<'a>(said: &str, all: &[&'a str]) -> Option<&'a str> {
        match name(said, all) {
            Fit::One(i) => Some(all[i]),
            _ => None,
        }
    }
    fn asked<'a>(said: &str, all: &[&'a str]) -> Vec<&'a str> {
        match name(said, all) {
            Fit::One(i) => panic!("{said} is taken for {}", all[i]),
            Fit::Few(few) => few.iter().map(|i| all[*i]).collect(),
            Fit::None => vec![],
        }
    }
    #[test]
    fn a_list_is_found_as_people_say_and_machines_hear_it() {
        let lists = [
            "Gym",
            "Gym 2025",
            "Road Trip",
            "Chill Evening",
            "Workout Hits",
            "Sunday Morning",
            "Party Mix",
            "Party 90s",
            "Naïve Nights",
            "K-Pop",
        ];
        for (said, found) in [
            ("my gym playlist", "Gym"),
            ("jim", "Gym"),
            ("gym twenty twenty five", "Gym 2025"),
            ("gym 2025", "Gym 2025"),
            ("the road trip playlist", "Road Trip"),
            ("rode trip", "Road Trip"),
            ("chill", "Chill Evening"),
            ("workout", "Workout Hits"),
            ("work out", "Workout Hits"),
            ("party nineties", "Party 90s"),
            ("kpop", "K-Pop"),
            ("k pop", "K-Pop"),
            ("naive nights", "Naïve Nights"),
        ] {
            assert_eq!(sure(said, &lists), Some(found), "{said}");
        }
        for (said, few) in [
            ("party", &["Party Mix", "Party 90s"][..]),
            // One letter more, another year, and a word from its middle.
            ("sunday mornings", &["Sunday Morning"]),
            ("gym 2024", &["Gym 2025"]),
            ("evening", &["Chill Evening"]),
            ("running", &[]),
            ("sleep", &[]),
            ("", &[]),
            ("?!", &[]),
        ] {
            let asks = asked(said, &lists);
            assert_eq!(asks.first(), few.first(), "{said}: {asks:?}");
            assert!(few.iter().all(|f| asks.contains(f)), "{said}: {asks:?}");
        }
        // Heard as a name, and only a part of one: that is not sure.
        assert_eq!(asked("jim", &["Gym 2025"]), ["Gym 2025"]);
        assert_eq!(asked("gym", &["Gym 2025", "Monday Gym"]).len(), 2);
        // One that is there twice is asked about, and one called "Music" can
        // still be named.
        assert_eq!(asked("gym", &["Gym", "Rock", "Gym"]), ["Gym", "Gym"]);
        assert_eq!(sure("my music", &["Music", "Gym"]), Some("Music"));
        let japan = ["ランニング", "通勤"];
        assert_eq!(sure("ランニング", &japan), Some("ランニング"));
        // Signs that make another word there, and none here.
        assert_eq!(sure("バス", &["ハス", "バス"]), Some("バス"));
        assert_eq!(sure("ไม่", &["ไม้"]), None);
        assert_eq!(sure("má", &["Mà"]), None);
        assert_eq!(sure("ma", &["Mà"]), Some("Mà"));
        // A band is meant by all of its name.
        assert_eq!(whole_name("the lanterns", &["Lanterns"]), Fit::One(0));
        assert_eq!(whole_name("elvis", &["Elvis Oak"]), Fit::Few(vec![0]));
    }
    /// Two ways to write one thing, and two things that are written alike.
    #[test]
    fn a_word_is_one_word_however_it_is_written() {
        for (a, b) in [
            ("Runnin’ Home", "running home"),
            ("Rock’n’Roll", "rock and roll"),
            ("Rock ’n’ Roll", "rock and roll"),
            ("Favourite Colours", "favorite colors"),
            ("Tango No. 5", "tango number five"),
            ("Mr. OK", "mister okay"),
            ("Xmas", "christmas"),
            ("10,000 Miles", "ten thousand miles"),
            ("1,250,000", "one million two hundred and fifty thousand"),
            ("101", "one hundred and one"),
            ("Year 2005", "year two thousand and five"),
            ("1984", "nineteen eighty four"),
            ("10 thousand", "ten thousand"),
        ] {
            assert_eq!(split(a, false), split(b, false), "{a} and {b}");
        }
        for (a, b) in [
            ("Mourning Song", "morning song"),
            ("Amour", "amor"),
            ("The Fourth", "the forth"),
            ("No One", "number one"),
            ("Cabin", "cabing"),
            ("‘Berlin’", "berling"),
            ("1, 2, 3", "123"),
            ("1,000,1", "10001"),
        ] {
            assert_ne!(split(a, false), split(b, false), "{a} and {b}");
        }
        // "One" is a number where a list has it, and else no word of a name.
        let lists = ["Workout 1", "Workout 2", "Office", "Focus"];
        assert_eq!(sure("workout one", &lists), Some("Workout 1"));
        assert_eq!(sure("the workout one", &lists), Some("Workout 1"));
        assert_eq!(sure("the office one", &lists), Some("Office"));
        assert_eq!(sure("my focus list", &lists), Some("Focus"));
        assert_eq!(asked("the workout one", &["Workout 2"]), ["Workout 2"]);
        assert_eq!(asked("office one", &["Office"]), ["Office"]);
    }
    /// The rest of a title is left out to play it, where it stands in brackets
    /// and no other one is there.
    #[test]
    fn the_only_one_is_played_without_its_brackets() {
        let by = "Jules";
        let only = |title: &'static str| [Tune { title, by }];
        for (said, there, takes) in [
            ("golden hour", "Golden Hour (Radio Edit)", true),
            ("golden hour", "Golden Hour - Radio Edit", true),
            ("satisfied", "(I Can’t Be) Satisfied", true),
            ("the song golden hour", "Golden Hour (Radio Edit)", true),
            ("golden hour", "Golden Hour - Part 2", false),
            ("golden hour", "Golden Hour Again (Live)", false),
            ("golden", "Golden Hour (Live)", false),
            ("golden hour", "Golden Hour (Karaoke Version)", false),
            ("golden hour two", "Golden Hour (Part 3)", false),
            ("be", "(I Can’t Be) Satisfied", false),
            ("a song for you", "For You", false),
            ("the song for you", "For You", false),
            ("the song called for you", "For You", true),
        ] {
            let all = only(there);
            let came = tune(said, Some("jules"), &all);
            assert_eq!(came == Fit::One(0), takes, "{said}: {there}: {came:?}");
            // What stays is asked about in each of these.
            assert_ne!(tune_to_keep(said, None, &all), Fit::One(0), "{said}");
        }
        let two = [
            Tune {
                title: "Golden Hour (Edit)",
                by,
            },
            Tune {
                title: "Golden Hour (Live)",
                by,
            },
        ];
        assert_eq!(tune("golden hour", None, &two), Fit::Few(vec![0, 1]));
    }
    #[test]
    fn only_what_sounds_the_same_does() {
        for (a, b) in [
            ("blew", "blue"),
            ("gym", "jim"),
            ("road", "rode"),
            ("night", "nite"),
            ("where", "were"),
            ("cosy", "cozy"),
            ("quiet", "kwiet"),
            ("engine", "enjin"),
            ("rhapsody", "rapsody"),
            ("little", "litle"),
            ("phone", "fone"),
            ("knew", "new"),
        ] {
            assert!(sounds(a, b), "{a} and {b}: {} {}", sound(a), sound(b));
        }
        for (a, b) in [
            ("ferries", "fairies"),
            ("get", "jet"),
            ("give", "jive"),
            ("now", "know"),
            ("look", "luke"),
            ("dead", "deed"),
            ("lazy", "lacy"),
            ("price", "prize"),
            ("mad", "made"),
            ("girl", "girls"),
            ("love", "lover"),
            ("lose", "loose"),
            ("feel", "fell"),
            ("good", "god"),
            ("soon", "son"),
            ("meet", "met"),
            ("been", "ben"),
            ("shoot", "shot"),
            ("mood", "mod"),
            ("moon", "mon"),
            ("who", "woo"),
            ("floor", "flour"),
            ("holy", "holly"),
            ("diner", "dinner"),
            ("bitter", "biter"),
            ("super", "supper"),
            ("later", "latter"),
            ("hallelujah", "halelujah"),
            ("quiet", "quite"),
            ("zip", "sip"),
            ("1998", "1999"),
            ("x", "ex"),
        ] {
            assert!(!sounds(a, b), "{a} and {b}: {} {}", sound(a), sound(b));
        }
    }

    const ALL: [Tune; 9] = [
        song("Blue Harbour (Live at the Pier)", "The Lanterns"),
        song("Blue Harbour - 2011 Remaster", "The Lanterns"),
        song("Blue Harbour", "The Lanterns"),
        song("Blue Harbour (Club Remix)", "The Lanterns & Kito"),
        song("Live Forever", "Ada Quill"),
        song("Paper Moon", "Ada Quill"),
        song("Paper Moon", "The Lanterns"),
        song("Quiet Engine (Karaoke Version)", "Sing Along"),
        song("Don’t Stop (feat. Kito)", "Ada Quill"),
    ];
    const fn song(title: &'static str, by: &'static str) -> Tune<'static> {
        Tune { title, by }
    }
    #[test]
    fn the_plain_song_is_meant_unless_the_words_ask_for_another() {
        for (said, by, fit) in [
            // A remaster is the song itself, and the first of them is taken.
            ("blue harbour", Some("the lanterns"), Fit::One(1)),
            ("blue harbor", Some("lanterns"), Fit::One(1)),
            ("the song blue harbour please", None, Fit::One(1)),
            ("blue harbour club remix", None, Fit::One(3)),
            ("the club remix of blue harbour", None, Fit::One(3)),
            ("live forever", None, Fit::One(4)),
            ("dont stop", None, Fit::One(8)),
            ("dont stop feat kito", None, Fit::One(8)),
            // There is more in the brackets than was said, and no other one.
            ("blue harbour live", Some("the lanterns"), Fit::One(0)),
            ("the live version of blue harbour", None, Fit::One(0)),
            // One word of who made it, far down in the line.
            ("blue harbour remix", Some("kito"), Fit::Few(vec![3])),
            // Two people have made one, and stand beside each other.
            ("paper moon", None, Fit::Few(vec![5, 6])),
            ("paper moon", Some("ada quill"), Fit::One(5)),
            ("paper moon", Some("quill"), Fit::Few(vec![5])),
            // Nobody has asked for a karaoke version, and it is all there is.
            ("quiet engine", None, Fit::Few(vec![7])),
            ("quiet engine karaoke", None, Fit::One(7)),
            ("the karaoke version of quiet engine", None, Fit::One(7)),
            // As a machine writes down what it hears.
            ("blew harbor", None, Fit::One(1)),
            // No version like that, so the plain one is not what was meant.
            ("paper moon acoustic", Some("ada quill"), Fit::Few(vec![5])),
            ("blue harbour", Some("somebody else"), Fit::None),
            ("silver engine", None, Fit::None),
            ("", None, Fit::None),
        ] {
            assert_eq!(tune(said, by, &ALL), fit, "{said} by {by:?}");
        }
    }
    #[test]
    fn a_namesake_far_down_is_asked_about_only_where_it_stays() {
        let mut all = vec![song("Paper Moon", "Ada Quill")];
        all.extend((0..4).map(|_| song("Other", "Somebody")));
        all.push(song("Paper Moon", "A Tribute to Ada Quill"));
        all.push(song("Paper Moon", "Oz"));
        assert_eq!(tune("paper moon", None, &all), Fit::One(0));
        assert_eq!(tune_to_keep("paper moon", None, &all), Fit::Few(vec![0, 6]));
        // Nor is one who only sings after others, wherever that stands.
        let kings = song("Paper Moon", "Karaoke Kings");
        let both = [kings, song("Paper Moon", "Ada Quill")];
        assert_eq!(tune("paper moon", None, &both), Fit::One(1));
        assert_eq!(
            tune("paper moon", Some("karaoke kings"), &both),
            Fit::One(0)
        );
        // Without a word on whose it is, a name that was said is not held.
        let nobody = [song("Paper Moon", "")];
        assert_eq!(tune("paper moon", Some("oz"), &nobody), Fit::Few(vec![0]));
        assert_eq!(tune("paper moon", None, &nobody), Fit::One(0));
    }
    #[test]
    fn one_song_is_itself_in_two_places() {
        let one = song("Blue Harbour", "The Lanterns");
        for (title, by, is) in [
            ("Blue Harbour", "The Lanterns", true),
            ("Blue Harbour - 2011 Remaster", "The Lanterns & Kito", true),
            ("Blue Harbour (feat. Oz) [Remastered]", "Lanterns", true),
            ("Blue Harbour", "", true),
            ("Blue Harbour (Live)", "The Lanterns", false),
            ("Blue Harbour", "Ada Quill", false),
            ("Blue", "The Lanterns", false),
            ("Blew Harbor", "The Lanterns", false),
        ] {
            assert_eq!(same(one, Tune { title, by }), is, "{title} by {by}");
        }
        assert!(is_by("the lanterns", "The Lanterns & Kito"));
        assert!(!is_by("the lanterns", "Ada Quill") && !is_by("the lanterns", ""));
        assert!(!very_same(one, song("Blue Harbour", "")));
        assert!(is_list("my gym playlist") && is_list("my focus list"));
        assert!(!is_list("gym") && !is_list("wish list") && !is_list("the list"));
        // It may be there already in another writing, or as another recording.
        for (title, by, may) in [
            ("Blue Harbour (with Kay)", "The Lanterns", true),
            ("Blue Harbour - Single Version", "The Lanterns & Oz", true),
            ("(My) Blue Harbour [Live]", "", true),
            ("Blue Harbour feat. Kay - Live", "Lanterns", true),
            ("Blue Harbour (with Kay)", "Oz", false),
            ("Blue Harbour Again", "The Lanterns", false),
        ] {
            assert_eq!(may_be(one, Tune { title, by }), may, "{title} by {by}");
        }
        for (title, by, alike) in [
            ("blue harbour", "the lanterns", true),
            ("Blue Harbor", "The Lanterns", false),
            ("Blue Harbour", "Lanterns", false),
            ("Blue Harbour (Live)", "The Lanterns", false),
        ] {
            assert_eq!(written_alike(one, Tune { title, by }), alike, "{title}");
        }
    }
    #[test]
    fn a_big_library_takes_no_time() {
        let names: Vec<String> = (0..10_000)
            .map(|i| {
                let colour = ["Blue", "Silent", "Golden", "Broken", "Electric"][i % 5];
                let thing = ["River", "Mirror", "Summer", "Engine"][i / 5 % 4];
                format!("{colour} {thing} {i}")
            })
            .collect();
        let all: Vec<&str> = names.iter().map(String::as_str).collect();
        let start = std::time::Instant::now();
        assert_eq!(sure("silent mirror 4206", &all), Some("Silent Mirror 4206"));
        // And the way through all of them, with nothing that is sure.
        assert_ne!(name("silent mirror 420", &all), Fit::None);
        let took = start.elapsed();
        println!("{took:?}");
        assert!(took < std::time::Duration::from_secs(5), "{took:?}");
    }
}
