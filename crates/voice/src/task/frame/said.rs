//! A request read part by part: what is ordered in it, what is only a text
//! that somebody is to get, and what is not to be. "Close Slack" is an order,
//! and it is none in "write “close Slack” to Anna", in "don't close Slack" and
//! in "what does Anna say about closing Slack".
//!
//! Where that cannot be told apart the answer is `Maybe`, and the person is
//! asked. It never reads more into the words than one of them says.
use super::{grammar::*, words::*};
use crate::desktop::app_key;
use std::{collections::HashSet, ops::Range};

/// What the words say about one act.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sure {
    /// They say not to, or say it in quotes alone.
    Never,
    /// It stands only in a text that is to be written, sought or played.
    Told,
    No,
    Maybe,
    Yes,
}
/// What an act is about.
#[derive(Clone, Copy, Debug)]
pub enum About<'a> {
    Any,
    App(&'a str),
    /// The window in front, which nobody has to name.
    Front,
}

/// What stands before a word.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Default)]
enum Stop {
    #[default]
    None,
    Join,
    Soft,
    Colon,
    Full,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Role {
    #[default]
    Free,
    /// In a part that says when.
    When,
    /// What is asked about.
    Asked,
    /// Behind a verb that takes a text, a title or a name.
    Near,
    /// In the text itself.
    Told,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum No {
    #[default]
    Not,
    /// The "not" may be about something beside it.
    Perhaps,
    Yes,
}
#[derive(Clone, Debug, Default)]
struct Word {
    word: String,
    /// Another form of the same verb, one that the lists have.
    plain: Option<&'static str>,
    quote: Option<usize>,
    stop: Stop,
    /// Part of a name with a "not" in it.
    name: bool,
    verb: bool,
    noun: bool,
    role: Role,
    no: No,
}
/// Words as the lists are held against them.
#[derive(Clone, Debug, Default)]
struct Bag {
    words: Vec<String>,
    text: String,
}
impl Bag {
    fn of<'a>(words: impl Iterator<Item = &'a Word>) -> Self {
        let words: Vec<String> = words
            .flat_map(|w| [Some(w.word.as_str()), w.plain])
            .flatten()
            .map(str::to_owned)
            .collect();
        let text = format!(" {} ", words.join(" "));
        Self { words, text }
    }
    fn says(&self, list: &[&str]) -> bool {
        !self.words.is_empty() && list.iter().any(|p| says(&self.words, &self.text, p))
    }
}
#[derive(Clone, Debug)]
struct Clause {
    at: Range<usize>,
    /// Whether an order in it is one beyond doubt.
    sure: bool,
    /// Only names something: "Discord and Epic", "in Discord".
    item: bool,
    /// What is ordered, what is not to be, what is a text, what is quoted.
    live: Bag,
    barred: Bag,
    told: Bag,
    quoted: Bag,
}
/// Where a name was said.
#[derive(Clone, Copy, Debug)]
struct Place {
    at: usize,
    len: usize,
    clause: usize,
}

#[derive(Clone, Debug, Default)]
pub struct Said {
    words: Vec<Word>,
    clauses: Vec<Clause>,
    /// Where the apps of this PC are named, with their keys.
    apps: Vec<(String, Place)>,
    /// What the person picked when they were asked.
    chosen: Vec<String>,
}

/// A word against the patterns of one word.
fn one(word: &Word, list: &[&str]) -> bool {
    list.iter().any(|p| one_is(word, p))
}
fn one_is(word: &Word, pattern: &str) -> bool {
    if spaceless(pattern) {
        return word.word.contains(pattern);
    }
    if pattern.contains(['+', ' ']) {
        return false;
    }
    let fits = |w: &str| match pattern.strip_suffix('*') {
        Some(start) => w.starts_with(start),
        None => w == pattern,
    };
    fits(&word.word) || word.plain.is_some_and(fits)
}
/// The length of the first of these phrases that begins here.
fn phrase(words: &[Word], at: usize, list: &[&str]) -> Option<usize> {
    list.iter()
        .filter_map(|p| {
            let mut len = 0;
            for part in p.split(' ') {
                let w = words.get(at + len)?;
                if w.word != part || w.quote.is_some() || len > 0 && w.stop == Stop::Full {
                    return None;
                }
                len += 1;
            }
            Some(len)
        })
        .max()
}

impl Said {
    /// `apps` are the keys of the apps on this PC, where they are known.
    pub fn read(said: &str, apps: Option<&HashSet<String>>) -> Self {
        let mut words = words_of(said);
        without_manners(&mut words);
        for at in 0..words.len() {
            if let Some(len) = phrase(&words, at, NAMES_WITH_NO) {
                words[at..at + len].iter_mut().for_each(|w| w.name = true)
            }
        }
        for w in &mut words {
            w.plain = FORMS
                .iter()
                .find(|(form, _)| match form.strip_suffix('*') {
                    Some(start) => w.word.starts_with(start),
                    None if spaceless(form) => w.word.contains(form),
                    None => w.word == *form,
                })
                .map(|(_, plain)| *plain);
            let verb = |p: &&&str| one_is(w, p) && !NOUNS.contains(*p);
            w.verb = VERBS.iter().any(|l| l.iter().any(|p| verb(&p))) || one(w, TAKES_LAST);
            w.noun = !w.verb && one(w, NOUNS);
        }
        let mut read = Self {
            words,
            ..Self::default()
        };
        let starts = read.starts();
        read.clauses = starts
            .iter()
            .enumerate()
            .map(|(n, at)| Clause {
                at: *at..starts.get(n + 1).copied().unwrap_or(read.words.len()),
                sure: true,
                item: false,
                live: Bag::default(),
                barred: Bag::default(),
                told: Bag::default(),
                quoted: Bag::default(),
            })
            .collect();
        if let Some(apps) = apps {
            read.find_apps(apps)
        }
        read.roles();
        read.negate();
        read.statements();
        for n in 0..read.clauses.len() {
            let words = &read.words[read.clauses[n].at.clone()];
            let open = |w: &&Word| w.quote.is_none() && matches!(w.role, Role::Free | Role::When);
            let live = Bag::of(words.iter().filter(open).filter(|w| w.no != No::Yes));
            let barred = Bag::of(words.iter().filter(open).filter(|w| w.no == No::Yes));
            let told = |w: &&Word| w.quote.is_none() && matches!(w.role, Role::Near | Role::Told);
            let told = Bag::of(words.iter().filter(told));
            let quoted = Bag::of(words.iter().filter(|w| w.quote.is_some()));
            let item = words.first().is_some_and(|w| w.stop < Stop::Colon)
                && words
                    .iter()
                    .all(|w| w.role == Role::Free && (w.quote.is_some() || !w.verb));
            let clause = &mut read.clauses[n];
            (clause.live, clause.barred, clause.told, clause.quoted) = (live, barred, told, quoted);
            clause.item = item;
        }
        read
    }

    /// Where the parts begin.
    fn starts(&self) -> Vec<usize> {
        let words = &self.words;
        let joins = |n: usize| words[n].quote.is_none() && JOINS.contains(&words[n].word.as_str());
        (0..words.len())
            .filter(|&n| {
                let w = &words[n];
                if n == 0 || w.stop > Stop::None {
                    return true;
                }
                if w.quote.is_some() || w.name {
                    return false;
                }
                let next = words.get(n + 1);
                // "Close Slack and Discord" is one part. "En" is "and" for
                // some and "in" for others.
                let order = |w: &Word| w.quote.is_none() && (w.verb || negative(w));
                let more = if w.word == "en" {
                    next.is_some_and(order)
                } else {
                    words[n + 1..]
                        .iter()
                        .enumerate()
                        .take_while(|(k, w)| w.stop == Stop::None && !joins(n + 1 + k))
                        .any(|(_, w)| order(w))
                        // "And note milk", but not "and a note from Anna".
                        || next.is_some_and(|w| w.word == "note" && w.stop == Stop::None)
                            && words.get(n + 2).is_some_and(|w| {
                                w.stop == Stop::None && !NOTE_FROM.contains(&w.word.as_str())
                            })
                };
                joins(n) && more || reason(words, n) || FIRST.contains(&w.word.as_str())
            })
            .collect()
    }

    fn find_apps(&mut self, apps: &HashSet<String>) {
        for (clause, c) in self.clauses.iter().enumerate() {
            let mut at = c.at.start;
            while at < c.at.end {
                let most = 4.min(self.words.len() - at);
                let found = (1..=most).rev().find_map(|len| {
                    let key = key_of(&self.words[at..at + len]);
                    let known = |k: &str| k.chars().count() >= 3 && apps.contains(k);
                    if known(&key) {
                        return Some((key, len));
                    }
                    // "Discorda", "Discord'u".
                    let w = &self.words[at].word;
                    let ending = ENDINGS
                        .iter()
                        .filter_map(|e| w.strip_suffix(e))
                        .find(|k| len == 1 && k.len() >= 4 && known(k));
                    ending.map(|k| (k.to_owned(), 1))
                });
                let len = found.as_ref().map_or(1, |(_, len)| *len);
                if let Some((key, len)) = found {
                    self.apps.push((key, Place { at, len, clause }))
                }
                at += len
            }
        }
    }

    /// What each word is there for.
    fn roles(&mut self) {
        /// A text that is being taken down.
        struct Text {
            /// The order after it can still be in it: "that Tom should close
            /// Discord and quit Slack".
            open: bool,
            colon: bool,
        }
        let mut text: Option<Text> = None;
        for n in 0..self.clauses.len() {
            let at = self.clauses[n].at.clone();
            let words = &mut self.words;
            let stop = words[at.start].stop;
            if let Some(t) = &mut text {
                t.colon |= stop == Stop::Colon;
            }
            if stop == Stop::Full && text.as_ref().is_some_and(|t| !t.colon) {
                text = None
            }
            let mut first = at.start;
            let mut polite = false;
            while first < at.end {
                let w = &words[first];
                let is = |list: &[&str]| list.contains(&w.word.as_str());
                if w.quote.is_some() || w.name {
                    break;
                }
                let begins = first == at.start && is(JOINS);
                if is(POLITE_START) {
                    polite = true
                } else if !begins && !is(FILLERS) || w.verb && first + 1 == at.end {
                    break;
                }
                first += 1
            }
            if first == at.end {
                continue;
            }
            let own = (at.start..=first).any(|k| FIRST.contains(&words[k].word.as_str()));
            let is = |k: usize, list: &[&str]| {
                words[k].quote.is_none() && !words[k].name && list.contains(&words[k].word.as_str())
            };
            let verbs =
                |from: usize| (from..at.end).any(|k| words[k].verb && words[k].quote.is_none());
            let mut all = None;
            if reason(words, at.start) || reason(words, first) {
                all = Some(Role::Asked)
            } else if let Some(t) = &text {
                let app = |k: usize| self.apps.iter().any(|(_, p)| p.at == k);
                let there = is(first, PLACES) && app(first + 1);
                let begins = words[first].quote.is_none()
                    && words[first].verb
                    && !words[first].word.ends_with("ing");
                let should = !begins && !there && (first..at.end).any(|k| is(k, MODALS));
                if own || is(first, MARKS) || !verbs(first) || should {
                    all = Some(Role::Told)
                } else {
                    let sure = (begins || there) && !t.open && !t.colon && !polite;
                    self.clauses[n].sure = sure;
                    if sure {
                        text = None
                    }
                }
            } else if question(words, first) {
                all = Some(Role::Asked)
            } else if own && stop == Stop::None && n > 0 {
                let before = &words[at.start - 1];
                all = (before.role == Role::Asked).then_some(Role::Asked)
            }
            if let Some(role) = all {
                words[at].iter_mut().for_each(|w| w.role = role);
                continue;
            }
            let taker = (at.start..at.end).find(|k| takes(words, *k, &self.apps));
            let until = taker.unwrap_or(at.end);
            for k in first..until {
                let is = |list: &[&str]| {
                    words[k].quote.is_none()
                        && !words[k].name
                        && list.contains(&words[k].word.as_str())
                };
                let role = if k > first && is(WONDERS) {
                    Role::Asked
                } else if is(WHEN) {
                    Role::When
                } else {
                    continue;
                };
                // "While I'm in a meeting" is now. With a verb in it, it may
                // tell of somebody.
                let now = is(WHILE) && !words[k..at.end].iter().any(|w| w.verb);
                words[k..at.end].iter_mut().for_each(|w| w.role = role);
                if role == Role::When && !now {
                    self.clauses[n].sure = false
                }
                break;
            }
            // In languages with the verb at the end the text stands before it.
            let last = words[at.clone()].iter().any(|w| one(w, TAKES_LAST));
            let Some(taker) = taker.filter(|k| words[*k].role != Role::Asked) else {
                self.clauses[n].sure &= !last;
                continue;
            };
            if taker + 1 == at.end && (first..taker).any(|k| words[k].verb) || last {
                self.clauses[n].sure = false
            }
            let word = |k: usize, list: &[&str]| list.contains(&words[k].word.as_str());
            let seeks = one(&words[taker], SEEKS);
            let mark = (taker + 1..at.end).find(|&k| {
                !seeks
                    && words[k].quote.is_none()
                    && word(k, MARKS)
                    && k + 1 < at.end
                    && !word(k + 1, NO_MARK)
            });
            let modal = (taker + 1..at.end).find(|&k| word(k, MODALS));
            text = Some(Text {
                open: modal.is_some_and(|k| words[k + 1..at.end].iter().any(|w| w.verb || w.noun)),
                colon: false,
            });
            for (k, w) in words.iter_mut().enumerate().take(at.end).skip(taker + 1) {
                w.role = if mark.is_some_and(|m| k > m) {
                    Role::Told
                } else {
                    Role::Near
                }
            }
        }
    }

    /// Marks what is not to be.
    fn negate(&mut self) {
        for n in 0..self.clauses.len() {
            let at = self.clauses[n].at.clone();
            let open = |w: &Word| {
                w.quote.is_none() && !w.name && matches!(w.role, Role::Free | Role::When)
            };
            if !self.words[at.clone()].iter().any(open) {
                continue;
            }
            let mut cover: Vec<(Range<usize>, No)> = Vec::new();
            let mut close: String = self.words[at.clone()]
                .iter()
                .filter(|w| open(w) && spaceless(&w.word))
                .map(|w| w.word.as_str())
                .collect();
            for no in NO_NO {
                close = close.replace(no, "");
            }
            if NO_BEHIND.iter().any(|p| close.contains(p))
                || NO_AHEAD.iter().any(|p| close.starts_with(p))
            {
                cover.push((at.clone(), No::Yes))
            }
            let words = &self.words;
            let first = at
                .clone()
                .find(|k| {
                    let w = words[*k].word.as_str();
                    !JOINS.contains(&w) && !FILLERS.contains(&w) && !POLITE_START.contains(&w)
                })
                .unwrap_or(at.start);
            for k in at.clone().filter(|k| open(&words[*k])) {
                let word = words[k].word.as_str();
                let next = words[k + 1..at.end].first();
                if let Some(len) = phrase(words, k, NO_PHRASES) {
                    cover.push((k + len..at.end, No::Yes))
                }
                if word == "stop" && next.is_some_and(|w| w.verb && w.word.ends_with("ing"))
                    || turkish(words, k, &at)
                {
                    cover.push((at.clone(), No::Yes))
                } else if word == "no" {
                    // Two languages say "no" for "in the".
                    let verb = |w: &Word| w.verb || w.noun;
                    let orders = next.is_some_and(|w| verb(w) || PRONOUNS.contains(&&*w.word));
                    let later = words[k + 1..at.end].iter().any(verb);
                    if orders || k <= first && !later {
                        cover.push((k + 1..at.end, No::Yes))
                    }
                } else if NO_BEFORE.contains(&word) {
                    cover.push((k + 1..at.end, No::Yes))
                } else if NO_AROUND.contains(&word) {
                    let small = |w: &Word| {
                        w.verb || SMALL.contains(&&*w.word) || PARTICLES.contains(&&*w.word)
                    };
                    let paired = words[at.start..k].iter().any(|w| w.word == "ne");
                    if k == first {
                        cover.push((k + 1..at.end, No::Yes))
                    } else if words[k - 1].verb || next.is_none_or(small) || paired {
                        cover.push((at.clone(), No::Yes))
                    } else {
                        cover.push((at.start..k, No::Perhaps));
                        cover.push((k + 1..at.end, No::Yes))
                    }
                }
            }
            for (range, no) in cover {
                for w in &mut self.words[range] {
                    if w.no != No::Yes {
                        w.no = no
                    }
                }
            }
        }
    }

    /// Takes the verbs out that order nothing: "I closed Steam already", "the
    /// mail about the lock", "Steam is closed". People say them beside their
    /// request, and a text in a window could take them for one.
    fn statements(&mut self) {
        for n in 0..self.clauses.len() {
            let at = self.clauses[n].at.clone();
            let words = &self.words;
            let said = |k: usize, list: &[&str]| {
                words[k].quote.is_none() && list.contains(&words[k].word.as_str())
            };
            let any = |range: Range<usize>, list: &[&str]| range.into_iter().any(|k| said(k, list));
            let wanted = any(at.clone(), WANTED);
            let later = any(at.clone(), FIRST) && any(at.clone(), BY_MYSELF_LATER);
            let told: Vec<usize> = at
                .clone()
                .filter(|&k| {
                    let w = &words[k];
                    let open = matches!(w.role, Role::Free | Role::When) && w.no != No::Yes;
                    let verb = w.verb || w.plain.is_some();
                    if !verb || w.quote.is_some() || w.name || !open {
                        return false;
                    }
                    let word = w.word.as_str();
                    if spaceless(word) {
                        return TOLD_AT_THE_END.iter().any(|e| word.ends_with(e))
                            || words[at.clone()]
                                .iter()
                                .any(|w| TOLD_WITHIN.iter().any(|p| w.word.contains(p)));
                    }
                    let mut from = k;
                    while from > at.start
                        && (said(from - 1, BY_MYSELF)
                            || said(from - 1, &["to"])
                                && from > at.start + 1
                                && said(from - 2, &["going", "about"])
                            || said(from - 1, &["going", "about"]) && from < k)
                    {
                        from -= 1
                    }
                    // "Ich will Slack schliessen" wants it, "I will" does not.
                    let wills = any(from..k, &["will"]) && said(from.max(1) - 1, &["ich"]);
                    let and = from > at.start && said(from - 1, &["i"]) && !one(w, ENGLISH);
                    let mine = from > at.start && said(from - 1, FIRST) && !wills && !and;
                    let topic = (at.start..k).any(|a| {
                        said(a, ABOUT) && !(a > at.start && said(a - 1, &["how", "what"]))
                    });
                    let thing = k > at.start && said(k - 1, TO_THE);
                    let ing = word.ends_with("ing") && !any(at.start..k, GOES_WITH_ING);
                    let past = word.ends_with("ed") || one(w, TELLS_OF);
                    mine || later || topic || thing || (ing || past && !wanted) && !said(k, NO_ING)
                })
                .collect();
            // "Too loud", and not "the wifi is off too".
            let too = at.clone().skip(1).any(|k| {
                let much = [LEVEL, UP, DOWN].iter().any(|l| one(&words[k], l));
                said(k - 1, TOO) && much && words[k].quote.is_none()
            });
            // "Anna will quit Steam" may be told to Sable or asked of it.
            let somebody = (at.start + 1..at.end).any(|k| {
                let free = |k: usize| words[k].role == Role::Free && words[k].quote.is_none();
                let small = [
                    POLITE_START,
                    FIRST,
                    FILLERS,
                    JOINS,
                    POINTS,
                    POINTS_BESIDE,
                    ANYTHING,
                ];
                said(k, THEY_DO)
                    && !too
                    && free(k)
                    && free(k - 1)
                    && !words[k - 1].verb
                    && !small.iter().any(|l| said(k - 1, l))
                    && !self
                        .apps
                        .iter()
                        .any(|(_, p)| (p.at..p.at + p.len).contains(&(k - 1)))
                    && words[k + 1..at.end].iter().any(|w| w.verb)
            });
            self.clauses[n].sure &= !somebody;

            // "Off" and "louder" are no verbs and order as much. In a part that
            // only says how things are, none of its words does.
            let first = at.clone().find(|&k| {
                let small = [JOINS, FILLERS, POLITE_START];
                words[k].quote.is_some() || !small.iter().any(|l| said(k, l))
            });
            let first = first.unwrap_or(at.start);
            let informs = |k: usize| [READS, FIND, SHOWS].iter().any(|l| one(&words[k], l));
            let orders = |k: usize| {
                words[k].quote.is_none() && words[k].verb && !informs(k) && !told.contains(&k)
            };
            let stands = (first + 1..at.end).find(|&k| {
                phrase(&words[..at.end], k, STANDS).is_some()
                    || STANDS
                        .iter()
                        .any(|p| p.ends_with('*') && one_is(&words[k], p))
            });
            let wish = wanted || too || said(at.start, MARKS);
            let mut silent: Vec<Range<usize>> = Vec::new();
            if let Some(k) = stands.filter(|_| !wish && !orders(first)) {
                // Said without a stop, the order may follow at once: "the
                // wifi is off turn it on".
                let next = (k + 2..at.end).find(|&k| orders(k) && !said(k - 1, &["to"]));
                silent.push(first..next.unwrap_or(at.end))
            }
            let ends = at.end.checked_sub(1).map(|k| words[k].word.as_str());
            let past = ends.is_some_and(|w| TOLD_AT_THE_END.iter().any(|e| w.ends_with(e)))
                || at
                    .clone()
                    .any(|k| TOLD_WITHIN.iter().any(|p| words[k].word.contains(p)));
            if (past || !told.is_empty()) && !at.clone().any(orders) {
                silent.push(first..at.end)
            }
            for k in at.clone() {
                let words = &words[..at.end];
                let digit = |k: usize| {
                    let w = words.get(k).map(|w| w.word.as_str());
                    w.is_some_and(|w| w.starts_with(|c: char| c.is_ascii_digit()))
                };
                // "About 40" is a number, and "how about" a wish.
                let topic = said(k, ABOUT)
                    && !digit(k + 1)
                    && !(k > at.start && said(k - 1, &["how", "what"]));
                let called = words[k].quote.is_none().then(|| phrase(words, k, CALLED));
                if topic {
                    silent.push(k + 1..at.end)
                } else if let Some(len) = called.flatten() {
                    silent.push(k + len..at.end)
                }
            }
            let silent = silent.into_iter().flatten().filter(|&k| {
                let w = &words[k];
                let app = |(_, p): &(String, Place)| (p.at..p.at + p.len).contains(&k);
                matches!(w.role, Role::Free | Role::When)
                    && w.quote.is_none()
                    && !(w.verb && informs(k))
                    && !self.apps.iter().any(app)
            });
            let told: Vec<usize> = told.iter().copied().chain(silent).collect();
            for k in told {
                self.words[k].role = Role::Asked
            }
        }
    }

    // ---- What is asked of it ----

    /// The person picked this when they were asked.
    pub fn chose(&mut self, answer: &str) {
        self.chosen.push(app_key(&fold(answer).join(" ")))
    }

    /// Whether a word of this list is an order somewhere.
    pub fn says(&self, list: &[&str]) -> bool {
        self.clauses.iter().any(|c| c.live.says(list))
    }
    /// The same in a part that has none of the others.
    pub fn says_beside(&self, list: &[&str], others: &[&[&str]]) -> bool {
        let clear = |c: &Clause| !others.iter().any(|l| c.live.says(l));
        self.clauses.iter().any(|c| c.live.says(list) && clear(c))
    }
    /// The parts that order something, each as its words, and whether it
    /// surely does.
    pub fn orders(&self) -> impl Iterator<Item = (&[String], bool)> {
        let live = self.clauses.iter().filter(|c| !c.live.words.is_empty());
        live.map(|c| (c.live.words.as_slice(), c.sure))
    }
    /// What stands in quotes, and what is in a text that somebody gets.
    pub fn quotes(&self) -> impl Iterator<Item = &[String]> {
        let quoted = self.clauses.iter().filter(|c| !c.quoted.words.is_empty());
        quoted.map(|c| c.quoted.words.as_slice())
    }
    pub fn texts(&self) -> impl Iterator<Item = &[String]> {
        let told = self.clauses.iter().filter(|c| !c.told.words.is_empty());
        told.map(|c| c.told.words.as_slice())
    }
    /// Whether one of these is what is to be found or shown.
    pub fn seeks(&self, list: &[&str]) -> bool {
        self.clauses.iter().any(|c| {
            c.told.says(list) && [FIND, OPEN, READS].iter().any(|verbs| c.live.says(verbs))
        })
    }
    /// Whether this word is said as the name of an app.
    pub fn names(&self, word: &str) -> bool {
        self.apps.iter().any(|(_, p)| {
            self.words[p.at..p.at + p.len]
                .iter()
                .any(|w| w.word == word)
        })
    }
    /// Whether each order of this kind names an app, and never this one.
    pub fn about_another(&self, list: &[&str], app: &str) -> bool {
        let key = app_key(&fold(app).join(" "));
        let mut orders = (0..self.clauses.len()).filter(|n| self.clauses[*n].live.says(list));
        orders.all(|n| {
            let mut named = self.apps.iter().filter(|(_, p)| p.clause == n).peekable();
            named.peek().is_some() && named.all(|(k, _)| *k != key)
        })
    }
    /// The parts that say what is not to be.
    pub fn refusals(&self) -> impl Iterator<Item = &[String]> {
        let barred = self.clauses.iter().filter(|c| !c.barred.words.is_empty());
        barred.map(|c| c.barred.words.as_slice())
    }
    /// The words that may name a control or a place: not those of a text that
    /// is to be written, and not what is to be left alone.
    pub fn naming(&self) -> impl Iterator<Item = &str> {
        self.words
            .iter()
            .filter(|w| {
                w.no != No::Yes
                    && match w.quote {
                        Some(_) => !matches!(w.role, Role::Near | Role::Told),
                        None => w.role != Role::Told,
                    }
            })
            .flat_map(|w| [Some(w.word.as_str()), w.plain])
            .flatten()
    }
    /// How many things are to be done, beside what is to be read, found or
    /// told to the person. Each part goes by its first verb.
    pub fn wants(&self) -> usize {
        let wants = self.clauses.iter().filter(|c| {
            let words = &self.words[c.at.clone()];
            // "Next song", "louder", "make it louder".
            if [LEVEL, NEXT, SHUFFLE, TIMER, ALARM, REMIND, BIN, SIGN_OUT]
                .iter()
                .any(|list| c.live.says(list))
            {
                return true;
            }
            let begins = words.iter().position(|w| {
                let is = |l: &[&str]| l.contains(&w.word.as_str());
                !is(JOINS) && !is(FILLERS) && !is(POLITE_START)
            });
            // "Google when the store opens."
            if begins.is_some_and(|k| GOOGLES.contains(&&*words[k].word)) {
                return false;
            }
            let verb = |(k, w): (usize, &Word)| {
                // "My open issues", "the last message".
                let thing = k > 0 && NOUN_AFTER.contains(&&*words[k - 1].word);
                let noun = w.noun && Some(k) == begins && (one(w, TAKES) || w.word == "call");
                w.quote.is_none()
                    && w.role == Role::Free
                    && w.no != No::Yes
                    && !thing
                    && (w.verb || noun)
            };
            let Some(at) = words.iter().enumerate().position(verb) else {
                return false;
            };
            let verb = &words[at];
            let next = words.get(at + 1).map_or("", |w| w.word.as_str());
            let writes = super::super::WRITES.contains(&verb.word.as_str());
            let informs = one(verb, READS) || one(verb, FIND) || one(verb, SHOWS);
            // "Write a poem" is for the person, "write to Anna" is not.
            let article = ["write", "draft", "compose"].contains(&verb.word.as_str())
                && ["a", "an", "for"].contains(&next);
            let to_whom = !self.apps.is_empty() || TOWARDS.contains(&next) && !article;
            if TO_ME.contains(&next) && one(verb, TAKES) || writes && !to_whom {
                return false;
            }
            let game = words
                .iter()
                .any(|w| ["game", "spiel", "jeu"].contains(&&*w.word));
            let weak = one(verb, WEAK) || one(verb, PLAY) && game;
            (!informs || one(verb, TELLS)) && (!weak || !self.apps.is_empty())
        });
        wants.count()
    }
    /// Whether one of the apps of this PC is in it.
    pub fn names_an_app(&self) -> bool {
        !self.apps.is_empty()
    }
    /// Whether the first word that says something is one of these.
    pub fn begins_with(&self, list: &[&str]) -> bool {
        let skip = |w: &&Word| {
            [JOINS, FILLERS, POLITE_START, FIRST]
                .iter()
                .any(|l| l.contains(&w.word.as_str()))
        };
        let first = self.words.iter().find(|w| !skip(w));
        first.is_some_and(|w| w.quote.is_none() && w.role == Role::Free && one(w, list))
    }

    /// Whether the person named this app, and not only to say that it is to
    /// be left alone.
    pub fn named(&self, app: &str, last: Option<&str>) -> bool {
        let key = app_key(&fold(app).join(" "));
        if key.is_empty() {
            return false;
        }
        if self.chosen.contains(&key) {
            return true;
        }
        let places = self.places(&key);
        if places.iter().any(|p| self.words[p.at].no != No::Yes) {
            return true;
        }
        let points = |c: usize| self.points(c, false);
        if let Some(p) = places.first() {
            return (p.clause + 1..self.clauses.len()).any(points);
        }
        // "It" is the app of the last act, unless they named one before.
        last.is_some_and(|l| app_key(l) == key)
            && self.apps.is_empty()
            && (0..self.clauses.len()).any(points)
    }

    /// Whether one of the verbs in `list` is an order about this.
    pub fn asks(&self, list: &[&str], about: About<'_>, last: Option<&str>) -> Sure {
        let key = match about {
            About::App(app) => app_key(&fold(app).join(" ")),
            _ => String::new(),
        };
        let places = self.places(&key);
        let last = last.map(app_key).filter(|l| *l == key).is_some();
        let (mut best, mut never) = (Sure::No, false);
        let (mut told, mut quoted) = (false, false);
        for (n, c) in self.clauses.iter().enumerate() {
            if c.live.says(list) {
                match self.pair(n, list, about, &key, &places, last) {
                    Sure::Never => never = true,
                    Sure::Yes if !c.sure => best = best.max(Sure::Maybe),
                    sure => best = best.max(sure),
                }
            }
            never |= c.barred.says(list) && self.barred(n, list, about, &places, last);
            told |= c.told.says(list);
            quoted |= c.quoted.says(list);
        }
        match (best, never) {
            (Sure::Yes, true) => Sure::Maybe,
            (Sure::Yes | Sure::Maybe, _) => best,
            (_, true) => Sure::Never,
            _ if self.says(list) => match about {
                About::App(_) if places.is_empty() && self.only_quoted(&key) => Sure::Never,
                _ => Sure::No,
            },
            _ if quoted => Sure::Never,
            _ if told => Sure::Told,
            _ => Sure::No,
        }
    }

    fn pair(
        &self,
        n: usize,
        list: &[&str],
        about: About<'_>,
        key: &str,
        places: &[Place],
        last: bool,
    ) -> Sure {
        let named = || self.apps.iter().any(|(_, p)| p.clause == n);
        match about {
            About::Any => return Sure::Yes,
            About::Front => {
                let here = !named()
                    && (self.clauses[n].live.says(FRONT)
                        || self.apps.is_empty() && (self.points(n, true) || self.bare(n, list)));
                return if here { Sure::Yes } else { Sure::No };
            }
            About::App(_) => {}
        }
        if self.chosen.iter().any(|c| c == key) {
            return Sure::Yes;
        }
        let here = places.iter().filter(|p| p.clause == n).map(|p| {
            let w = &self.words[p.at];
            match (w.no, w.role) {
                (No::Yes, _) => Sure::Never,
                (No::Perhaps, _) | (_, Role::Asked) => Sure::Maybe,
                _ => Sure::Yes,
            }
        });
        if let Some(sure) = here.max() {
            return sure;
        }
        if let Some(sure) = self.listed(n, places) {
            return sure;
        }
        if named() || !self.points(n, true) && !self.bare(n, list) {
            return Sure::No;
        }
        match places.iter().rfind(|p| p.clause < n) {
            Some(p) => {
                let other = |(k, o): &(String, Place)| {
                    k != key && o.at > p.at && o.clause < n && self.words[o.at].no != No::Yes
                };
                let words = &self.words[self.clauses[p.clause].at.clone()];
                let done_with = words.iter().any(|w| one(w, DONE_WITH));
                let no = self.words[p.at].no == No::Yes && !done_with;
                if no || self.apps.iter().any(other) {
                    Sure::Maybe
                } else {
                    Sure::Yes
                }
            }
            None if last && self.apps.is_empty() && self.points(n, true) => Sure::Yes,
            None => Sure::No,
        }
    }
    /// In the names that go on after a part: "quit Steam, Discord and Epic".
    fn listed(&self, n: usize, places: &[Place]) -> Option<Sure> {
        for (k, c) in self.clauses.iter().enumerate().skip(n + 1) {
            if !c.item {
                return None;
            }
            let Some(p) = places.iter().find(|p| p.clause == k) else {
                continue;
            };
            let rest = c.at.clone().filter(|w| {
                let inside = (p.at..p.at + p.len).contains(w);
                !inside && !self.small(*w) && !negative(&self.words[*w])
            });
            return Some(if self.words[p.at].no == No::Yes {
                Sure::Never
            } else if rest.count() <= 1 {
                Sure::Yes
            } else {
                Sure::Maybe
            });
        }
        None
    }
    /// Whether what is not to be is this.
    fn barred(
        &self,
        n: usize,
        list: &[&str],
        about: About<'_>,
        places: &[Place],
        last: bool,
    ) -> bool {
        match about {
            About::Any => true,
            About::Front => !self.apps.iter().any(|(_, p)| p.clause == n),
            About::App(_) => {
                let named = self.apps.iter().any(|(_, p)| p.clause == n);
                // "Close Slack without closing Discord" is no "not" for Slack.
                let live = self.clauses[n].live.says(list);
                let here = |p: &Place| p.clause == n && (!live || self.words[p.at].no == No::Yes);
                places.iter().any(here)
                    || self.listed(n, places).is_some()
                    || self.clauses[n].barred.says(ANYTHING)
                    || !named
                        && (self.points(n, true) || self.bare(n, list))
                        && (last || places.iter().any(|p| p.clause < n))
            }
        }
    }

    fn small(&self, at: usize) -> bool {
        let w = self.words[at].word.as_str();
        [
            SMALL,
            FILLERS,
            JOINS,
            PARTICLES,
            POLITE_START,
            POINTS,
            FIRST,
            TO_ME,
        ]
        .iter()
        .any(|l| l.contains(&w))
    }
    /// Whether a part has nothing in it beside its verb: "and mute me".
    fn bare(&self, n: usize, list: &[&str]) -> bool {
        self.clauses[n].at.clone().all(|k| {
            let w = &self.words[k];
            matches!(w.role, Role::Near | Role::Told)
                || w.quote.is_none() && (w.verb || negative(w) || one(w, list) || self.small(k))
        })
    }
    /// Whether a part has a word that stands for something named before.
    /// `order` leaves out what only asks.
    fn points(&self, n: usize, order: bool) -> bool {
        let at = self.clauses[n].at.clone();
        let words = &self.words[at];
        let open = |w: &&Word| {
            w.quote.is_none() && w.role != Role::Told && !(order && w.role == Role::Asked)
        };
        if Bag::of(words.iter().filter(open)).says(POINTS) {
            return true;
        }
        words
            .iter()
            .enumerate()
            .filter(|(_, w)| open(w))
            .any(|(k, w)| {
                let before = k.checked_sub(1).map(|k| &words[k]);
                let next = words.get(k + 1);
                let is =
                    |w: Option<&Word>, list: &[&str]| w.is_some_and(|w| list.contains(&&*w.word));
                if w.word == "there" {
                    return !is(before, NOT_THERE) && !is(next, NOT_THERE);
                }
                let verb = |w: Option<&Word>| w.is_some_and(|w| w.verb);
                POINTS_BESIDE.contains(&w.word.as_str())
                    && (verb(before) || verb(next))
                    && (next.is_none()
                        || verb(next)
                        || [PARTICLES, FILLERS, JOINS].iter().any(|l| is(next, l)))
            })
    }

    /// Where the person named the app with this key as an app. Not where the
    /// name is in a text, unless that says where the text goes.
    fn places(&self, key: &str) -> Vec<Place> {
        let mut found = Vec::new();
        for (at, len) in self.windows(key) {
            let w = &self.words[at];
            let valid = match (w.quote, w.role) {
                (Some(quote), role) => {
                    // The whole of what is in the quotes, and no text.
                    let whole = self.words.iter().filter(|w| w.quote == Some(quote)).count();
                    whole == len && !matches!(role, Role::Near | Role::Told)
                }
                (None, Role::Told) => {
                    let before = |k: usize| {
                        let k = at.checked_sub(k)?;
                        Some(self.words[k].word.as_str())
                    };
                    let place = |k| before(k).is_some_and(|w| PLACES.contains(&w));
                    place(1) || place(2) && before(1).is_some_and(|w| SMALL.contains(&w))
                }
                _ => true,
            };
            if valid {
                let clause = self.clauses.iter().position(|c| c.at.contains(&at));
                let clause = clause.unwrap_or_default();
                found.push(Place { at, len, clause })
            }
        }
        found
    }
    fn only_quoted(&self, key: &str) -> bool {
        let mut all = self.windows(key).into_iter().peekable();
        all.peek().is_some() && all.all(|(at, _)| self.words[at].quote.is_some())
    }
    /// Every run of words that is this name, by any of the names it goes by.
    fn windows(&self, key: &str) -> Vec<(usize, usize)> {
        if key.is_empty() {
            return Vec::new();
        }
        let words = &self.words;
        let mut found = Vec::new();
        for at in 0..words.len() {
            let most = 5.min(words.len() - at);
            let len = (1..=most)
                .rev()
                .find(|len| key_of(&words[at..at + len]) == key);
            let one = &words[at].word;
            if let Some(len) = len {
                found.push((at, len))
            } else if inflected(one, key) || spaceless(key) && one.contains(key) {
                found.push((at, 1))
            }
        }
        found
    }
}

fn key_of(words: &[Word]) -> String {
    let all: Vec<_> = words.iter().map(|w| w.word.as_str()).collect();
    app_key(&all.join(" "))
}
fn negative(w: &Word) -> bool {
    !w.name && {
        let word = w.word.as_str();
        NO_BEFORE.contains(&word)
            || NO_AROUND.contains(&word)
            || NO_AHEAD.iter().any(|p| word.starts_with(p))
            || NO_BEHIND.iter().any(|p| word.contains(p))
    }
}
/// "Because", in languages where the same word means something else too only
/// at the head of a part.
fn reason(words: &[Word], at: usize) -> bool {
    let w = &words[at];
    if w.quote.is_some() {
        return false;
    }
    let word = w.word.as_str();
    let next = words.get(at + 1).map_or("", |w| w.word.as_str());
    match word {
        "want" | "cause" | "bo" => w.stop > Stop::None,
        "car" => ["il", "elle", "je", "jai", "cest", "on"].contains(&next),
        "ya" => next == "que",
        "так" => next == "как",
        _ => REASONS.contains(&word),
    }
}
/// Whether a part that begins here asks something.
fn question(words: &[Word], first: usize) -> bool {
    let w = &words[first];
    if w.quote.is_some() || w.name {
        return false;
    }
    let next = words.get(first + 1).map_or("", |w| w.word.as_str());
    match w.word.as_str() {
        // "Do close it" is an order.
        "do" => ["you", "i", "we", "they", "the", "my", "any"].contains(&next),
        word => super::super::ASKS.contains(&word),
    }
}
/// Whether this verb takes the words after it as a text, a title or a name.
fn takes(words: &[Word], at: usize, apps: &[(String, Place)]) -> bool {
    let w = &words[at];
    if w.quote.is_some() || w.name || !one(w, TAKES) {
        return false;
    }
    let is = |k: Option<usize>, list: &[&str]| {
        let word = k.and_then(|k| words.get(k)).filter(|w| w.quote.is_none());
        word.is_some_and(|w| list.contains(&w.word.as_str()))
    };
    if is(at.checked_sub(1), NOUN_AFTER) {
        return false;
    }
    if is(Some(at + 1), TO_ME) && !one(w, REMINDS) {
        return false;
    }
    // "Tell Spotify to pause" is an order to Sable.
    !(one(w, TELLS) && apps.iter().any(|(_, p)| p.at == at + 1))
}
/// "Kapatma" is "do not close".
fn turkish(words: &[Word], at: usize, clause: &Range<usize>) -> bool {
    let word = words[at].word.as_str();
    TURKISH.iter().any(|stem| {
        let Some(rest) = word.strip_prefix(stem) else {
            return false;
        };
        // A short one could be a name: "open Acme".
        let object = at > clause.start && {
            let before = &words[at - 1];
            !before.verb && before.word.ends_with(['i', 'u'])
        };
        NO_TURKISH.contains(&rest) && (stem.len() >= 5 || object && at + 1 == clause.end)
    })
}

// ---- From letters to words ----

/// The request without what stands in quotes.
pub fn unquoted(said: &str) -> String {
    let text: Vec<char> = said.chars().collect();
    let mut out = String::new();
    let mut quote = None;
    for (at, &c) in text.iter().enumerate() {
        match quote {
            Some(open) => {
                let single = matches!(open, '\'' | '‘');
                let word = text.get(at + 1).is_some_and(|c| c.is_alphanumeric());
                if closes(open, c) && !(single && word) {
                    quote = None
                }
            }
            None if opens(&text, at) => {
                out.push(' ');
                quote = Some(c)
            }
            None => out.push(c),
        }
    }
    out
}
pub(super) fn closes(open: char, c: char) -> bool {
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
/// Whether a quote begins here. A single one also stands inside words.
pub(super) fn opens(text: &[char], at: usize) -> bool {
    let before = at.checked_sub(1).map(|k| text[k]);
    let after = text.get(at + 1);
    let word = |c: &char| c.is_alphanumeric();
    match text[at] {
        '"' => {
            // Without a second one after it, 27" is a length.
            !before.is_some_and(|c| c.is_ascii_digit()) || text[at + 1..].contains(&'"')
        }
        '“' | '”' | '„' | '«' | '»' | '‹' | '›' | '「' | '『' | '《' | '`' => true,
        c @ ('\'' | '‘') => {
            !before.is_some_and(|c| word(&c))
                && after.is_some_and(word)
                && (at + 2..text.len())
                    .any(|k| closes(c, text[k]) && !text.get(k + 1).is_some_and(word))
        }
        _ => false,
    }
}
fn stop(text: &[char], at: usize) -> Stop {
    let near = |k: Option<usize>| k.and_then(|k| text.get(k)).copied().unwrap_or(' ');
    let (before, after) = (near(at.checked_sub(1)), near(Some(at + 1)));
    let digits = before.is_ascii_digit() && after.is_ascii_digit();
    let ends = !after.is_alphanumeric();
    match text[at] {
        '\n' | '。' | '！' | '？' => Stop::Full,
        '.' | '!' | '?' if ends && after != '/' => Stop::Full,
        '…' => Stop::Full,
        ':' if !digits && !matches!(after, '/' | '\\') => Stop::Colon,
        '：' => Stop::Colon,
        ',' | ';' if !digits => Stop::Soft,
        '、' | '，' | '；' | '(' | ')' | '–' | '—' => Stop::Soft,
        '-' if before == ' ' && after == ' ' => Stop::Soft,
        _ => Stop::None,
    }
}

fn words_of(said: &str) -> Vec<Word> {
    let text: Vec<char> = said.chars().collect();
    let mut words: Vec<Word> = Vec::new();
    let mut piece = String::new();
    let mut waits = Stop::None;
    let (mut quote, mut quotes) = (None, 0);
    let mut flush = |piece: &mut String, quote: Option<usize>, waits: &mut Stop| {
        for word in fold(piece) {
            for (n, part) in segments(&word).into_iter().enumerate() {
                let stop = if n == 0 {
                    std::mem::take(waits)
                } else {
                    part.1
                };
                words.push(Word {
                    word: part.0,
                    quote,
                    stop: stop.max(part.1),
                    ..Word::default()
                })
            }
        }
        piece.clear()
    };
    for at in 0..text.len() {
        let c = text[at];
        if let Some((open, n)) = quote {
            let single = matches!(open, '\'' | '‘');
            let word = text.get(at + 1).is_some_and(|c| c.is_alphanumeric());
            if closes(open, c) && !(single && word) {
                flush(&mut piece, Some(n), &mut waits);
                quote = None
            } else {
                piece.push(c)
            }
        } else if opens(&text, at) {
            flush(&mut piece, None, &mut waits);
            quotes += 1;
            quote = Some((c, quotes))
        } else {
            match stop(&text, at) {
                Stop::None => piece.push(c),
                stop => {
                    flush(&mut piece, None, &mut waits);
                    waits = waits.max(stop)
                }
            }
        }
    }
    flush(&mut piece, quote.map(|(_, n)| n), &mut waits);
    // Verbs that end like this are followed by the next thing to do.
    for n in 1..words.len() {
        let (before, w) = (&words[n - 1], &words[n]);
        let goes_on = GOES_ON.iter().any(|g| w.word.starts_with(g));
        let ends = |list: &[&str]| list.iter().any(|e| before.word.ends_with(e));
        if w.stop == Stop::None
            && w.quote.is_none()
            && before.quote.is_none()
            && spaceless(&before.word)
            && (ends(&["て", "で", "ずに"]) && ends(VERB_ENDS) && !goes_on || ends(&["고", "지만"]))
        {
            words[n].stop = Stop::Join
        }
    }
    words
}
/// A run of letters without spaces, cut where it goes from one script to
/// another and where a new part of the request begins in it.
fn segments(word: &str) -> Vec<(String, Stop)> {
    if !spaceless(word) {
        return vec![(word.to_owned(), Stop::None)];
    }
    let chars: Vec<char> = word.chars().collect();
    let text = |from: usize, to: usize| chars[from..to].iter().collect::<String>();
    let wide = |c: char| spaceless(c.encode_utf8(&mut [0; 4]));
    // What only looks like a "not" is not cut.
    let mut kept = vec![false; chars.len()];
    for no in NO_NO {
        let len = no.chars().count();
        for at in 0..(chars.len() + 1).saturating_sub(len) {
            if text(at, at + len) == **no {
                kept[at + 1..at + len].iter_mut().for_each(|k| *k = true);
                kept[at] = true
            }
        }
    }
    let mut parts = vec![(0, Stop::None)];
    let kana = chars.iter().any(|c| matches!(c, '\u{3040}'..='\u{30ff}'));
    for at in 1..chars.len() {
        let rest = text(at, chars.len());
        let before = text(0, at);
        let ahead = |list: &[&str]| list.iter().any(|p| rest.starts_with(p));
        let behind = |list: &[&str]| list.iter().any(|p| before.ends_with(p));
        let no = !kept[at] && ahead(NO_AHEAD) && !behind(&["不"]);
        let then = kana && behind(VERB_ENDS) && behind(&["て", "で", "ずに"]) && !ahead(GOES_ON);
        let cut = if ahead(PART_AHEAD) || no || then {
            Some(Stop::Join)
        } else if wide(chars[at]) != wide(chars[at - 1]) || !kana && behind(TAKES_AHEAD) {
            Some(Stop::None)
        } else {
            None
        };
        if let Some(stop) = cut {
            parts.push((at, stop))
        }
    }
    let ends = parts.iter().skip(1).map(|p| p.0).chain([chars.len()]);
    parts
        .iter()
        .zip(ends)
        .map(|((from, stop), to)| (text(*from, to), *stop))
        .collect()
}
/// Takes out what is only a way of asking.
fn without_manners(words: &mut Vec<Word>) {
    let mut at = 0;
    while at < words.len() {
        let Some(len) = phrase(words, at, POLITE) else {
            at += 1;
            continue;
        };
        let stop = words[at].stop;
        words.drain(at..at + len);
        if let Some(next) = words.get_mut(at) {
            next.stop = next.stop.max(stop)
        }
    }
}

/// The verbs that can begin an order.
const VERBS: &[&[&str]] = &[
    OPEN, CLOSE, PAUSE, PLAY, FIND, ADD, WORK, CHANGE, LOCK, RESTART, UNDO, REMIND, TAKES, CLICKS,
    MOVES, READS,
];

#[cfg(test)]
mod tests {
    use super::*;
    use Sure::*;

    fn read(said: &str) -> Said {
        let apps = ["discord", "slack", "steam", "spotify", "epic", "outlook"];
        Said::read(said, Some(&apps.map(str::to_owned).into()))
    }
    fn close(said: &str, app: &str) -> Sure {
        read(said).asks(CLOSE, About::App(app), None)
    }
    /// All that is wrong at once, and not only the first of it.
    fn right(all: impl IntoIterator<Item = (String, Sure, Sure)>) {
        let wrong: Vec<_> = all
            .into_iter()
            .filter(|(_, got, want)| got != want)
            .map(|(said, got, want)| format!("{said}: {got:?}, not {want:?}"))
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn an_order_is_told_from_what_only_has_the_words_of_one() {
        let all = [
            ("quit Discord", "Discord", Yes),
            ("could you please close Discord for me", "Discord", Yes),
            ("ok, close Discord", "Discord", Yes),
            ("I want you to close Discord", "Discord", Yes),
            (
                "write hello to Anna in Slack and quit Discord",
                "Discord",
                Yes,
            ),
            ("play some jazz and then quit Steam", "Steam", Yes),
            (
                "read the last message in Discord and quit Steam",
                "Steam",
                Yes,
            ),
            ("tell me what Discord says and close Slack", "Slack", Yes),
            (
                "schreib Anna in Slack hallo und beende Discord",
                "Discord",
                Yes,
            ),
            ("ferme Discord parce que Slack est lent", "Discord", Yes),
            ("tell Spotify to stop", "Spotify", Yes),
            ("close “Slack”", "Slack", Yes),
            // Named in a list, or by a word that points to it.
            ("quit Steam, Discord and Epic", "Epic", Yes),
            ("quit Steam, Discord and Epic", "Discord", Yes),
            ("read Discord and then quit it", "Discord", Yes),
            ("open Discord, wait a bit, then close it", "Discord", Yes),
            ("lies Discord vor und mach es dann zu", "Discord", Yes),
            ("lis Discord et ferme-le", "Discord", Yes),
            ("in Discord, close the window", "Discord", No),
            // Only spoken of.
            ("what does Anna say about closing Discord", "Discord", No),
            ("read what Anna wrote about closing Discord", "Discord", No),
            ("why did Discord close", "Discord", No),
            ("open Steam because Anna closed Discord", "Discord", No),
            ("read Discord and close Slack", "Discord", No),
            // Quoted, or in a text.
            ("write “quit Slack” to Anna in Discord", "Slack", Never),
            ("schreib „beende Slack“ an Anna", "Slack", Never),
            ("écris « ferme Slack » à Anna", "Slack", Never),
            ("translate \"close Slack", "Slack", Never),
            ("Annaに「Slackを閉じて」と送って", "Slack", Never),
            ("write to Anna that I closed Slack", "Slack", Told),
            ("tell Anna to quit Slack", "Slack", Told),
            ("remind me to close Slack", "Slack", Told),
            ("sag Anna dass sie Slack beenden soll", "Slack", Told),
            ("dile a Anna que cierre Slack", "Slack", Told),
            ("text Anna I closed Slack", "Slack", Told),
            // It may be in the text still.
            (
                "tell Anna to close Slack and quit Discord",
                "Discord",
                Maybe,
            ),
            ("write to Anna: I am late. Close Slack", "Slack", Maybe),
        ];
        right(all.map(|(said, app, want)| (format!("{said} / {app}"), close(said, app), want)))
    }

    #[test]
    fn a_no_is_about_its_own_verb_in_every_language() {
        let all = [
            ("close Slack but don't close Discord", true),
            ("close Slack, not Discord", true),
            ("close Slack and never close Discord", true),
            ("close Slack without closing Discord", true),
            ("close Slack instead of Discord", true),
            ("please don’t quit Discord", false),
            ("do not close Discord", false),
            ("stop closing Discord", false),
            ("schließ Slack aber schließ Discord nicht", true),
            ("schließ Slack, nicht Discord", true),
            ("beende Discord nicht", false),
            ("bitte Discord nicht beenden", false),
            ("mach Discord nicht zu", false),
            ("ferme Slack mais ne ferme pas Discord", true),
            ("ferme pas Discord", false),
            ("cierra Slack pero no cierres Discord", true),
            ("no cierres Discord", false),
            ("chiudi Slack ma non chiudere Discord", true),
            ("fecha o Slack mas não feches o Discord", true),
            ("sluit Slack maar sluit Discord niet", true),
            ("zamknij Slacka ale nie zamykaj Discorda", true),
            ("закрой Slack, но не закрывай Discord", true),
            ("закрий Slack, але не закривай Discord", true),
            ("Slack'i kapat ama Discord'u kapatma", true),
            ("Slackを閉じて、Discordは閉じないで", true),
            ("Slackを閉じてDiscordは閉じないでください", true),
            ("关闭Slack但不要关闭Discord", true),
            ("别关闭Discord", false),
            ("Slack은 닫고 Discord는 닫지 마", true),
        ];
        right(all.map(|(said, _)| (said.into(), close(said, "Discord"), Never)));
        let slack = |yes| if yes { Yes } else { No };
        right(all.map(|(said, yes)| (format!("{said} / Slack"), close(said, "Slack"), slack(yes))));
        // These have a "not" in them and say none.
        let all = [
            "why don't you close Discord",
            "don't forget to close Discord",
            "close Discord, will you, or not",
            "never mind, close Discord",
            "vergiss nicht Discord zu schließen",
            "n'oublie pas de fermer Discord",
            "Discordを忘れずに閉じて",
            "别忘了关闭Discord",
            "fecha o Discord no computador",
            "I can’t hear a thing, close Discord",
            "close Discord without saving",
        ];
        right(all.map(|said| (said.into(), close(said, "Discord"), Yes)));
        let disturb = "turn on do not disturb";
        assert!(read(disturb).says(&["turn+on"]) && read(disturb).refusals().count() == 0);
    }

    #[test]
    fn the_last_app_is_meant_only_by_a_word_that_points_to_it() {
        let named = |said: &str| read(said).named("Outlook", Some("Outlook"));
        for said in [
            "close it",
            "what does it say",
            "turn that off",
            "go back there",
            "quit that app",
            "schließ es",
            "kannst du das schließen",
            "mach sie zu",
            "ferme-la",
            "peux-tu le fermer",
            "ciérralo ahí",
            "zamknij to",
            "закрой его",
            "それを閉じて",
            "关闭它",
        ] {
            assert!(named(said), "{said}");
        }
        for said in [
            "what does Discord say",
            "read it in Discord",
            "close the door",
            "is there a new message",
            "hello there",
            "schließ das Fenster",
            "ferme la porte",
            "make the text bigger",
            "それはいいけど Discord を読んで",
        ] {
            assert!(!named(said), "{said}");
        }
    }

    #[test]
    fn the_window_in_front_has_to_be_meant() {
        let front = |said: &str| read(said).asks(CLOSE, About::Front, None);
        for said in [
            "close this window",
            "close it",
            "mach das Fenster zu",
            "ferme cette fenêtre",
        ] {
            assert_eq!(front(said), Yes, "{said}");
        }
        for said in [
            "close the Discord window",
            "read Discord and close it",
            "close the door",
        ] {
            assert_eq!(front(said), No, "{said}");
        }
    }
}
