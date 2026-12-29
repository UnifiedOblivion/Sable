//! Whether a model's text still says what the speaker said.
//!
//! A model may take out what was never meant to be written and nothing else.
//! The answer is laid beside the take word by word. A word that is missing
//! has to be one of these: a sound, a word that builds a sentence, a stammer,
//! something the speaker took back, or a point that is still there where it
//! was said again. A word that is new has to be one that builds a sentence.
//! Anything else is a change, and the answer is not used. A word no list
//! knows counts as something that was said, so a gap in a list leaves a
//! filler in and never lets a change through.
//!
//! These checks decide if an answer is used, sentence by sentence where one
//! part of it is at fault.
use super::{
    tokens::{tokens, Token},
    tongue::{Cue, Lexicon},
};
use platform_win::preferences::CleanupStrength;
use std::collections::{BTreeSet, HashMap};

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

/// Words that open a further clause without a mark before them.
fn joins(code: &str, word: &str) -> bool {
    match code {
        "en" => matches!(word, "and" | "but" | "so" | "because"),
        "de" => matches!(word, "und" | "aber" | "weil" | "denn"),
        "es" => matches!(word, "y" | "pero" | "porque"),
        "fr" => matches!(word, "et" | "mais" | "parce" | "donc"),
        "it" => matches!(word, "e" | "ma" | "perché" | "quindi"),
        "pt" => matches!(word, "e" | "mas" | "porque"),
        "nl" => matches!(word, "en" | "maar" | "omdat" | "want"),
        "pl" => matches!(word, "i" | "ale" | "bo" | "więc"),
        "sv" => matches!(word, "och" | "men" | "eftersom" | "og" | "fordi"),
        _ => false,
    }
}

/// Words of turning and limiting that a style which rewrites may still not
/// lose. What a speaker can, should and will do is checked in full only
/// where nothing is rewritten.
fn turns(kind: &str) -> bool {
    !matches!(
        kind,
        "can" | "should" | "will" | "would" | "want" | "need" | "have to"
    )
}

struct Text {
    words: Vec<Token>,
    /// The clause each word is in.
    clause: Vec<usize>,
}

impl Text {
    fn new(text: &str, lexicon: &Lexicon) -> Self {
        Self::from(tokens(text, lexicon), lexicon)
    }

    fn from(words: Vec<Token>, lexicon: &Lexicon) -> Self {
        let mut at = 0;
        let clause = words
            .iter()
            .map(|w| {
                at += usize::from(joins(lexicon.tongue.code, &w.key));
                let own = at;
                at += usize::from(w.ends);
                own
            })
            .collect();
        Self { words, clause }
    }

    fn kinds(&self) -> Vec<(usize, &'static str)> {
        self.words
            .iter()
            .enumerate()
            .filter_map(|(i, w)| Some((i, w.word.kind.filter(|k| turns(k))?)))
            .collect()
    }

    fn carries(&self, i: usize) -> bool {
        self.words[i].word.content()
    }

    /// What the word at `i` turns or limits: the next points of its clause,
    /// or the ones before it where it closes the clause.
    fn scope(&self, i: usize) -> Vec<String> {
        let own = |j: &usize| self.clause[*j] == self.clause[i] && self.carries(*j);
        let next: Vec<_> = (i + 1..self.words.len())
            .take_while(|&j| self.clause[j] == self.clause[i])
            .filter(own)
            .take(4)
            .map(|j| stem(&self.words[j].key))
            .collect();
        if !next.is_empty() {
            return next;
        }
        (0..i)
            .rev()
            .filter(own)
            .take(2)
            .map(|j| stem(&self.words[j].key))
            .collect()
    }

    fn has(&self, word: &str) -> bool {
        (0..self.words.len()).any(|i| self.carries(i) && stem(&self.words[i].key) == word)
    }

    /// Whether a clause that holds `word` also holds a word of one of `kinds`.
    fn bound(&self, word: &str, kinds: &[(usize, &'static str)], like: &str) -> bool {
        (0..self.words.len()).any(|j| {
            self.carries(j)
                && stem(&self.words[j].key) == word
                && kinds
                    .iter()
                    .any(|&(i, k)| same_kind(like, k) && self.clause[i] == self.clause[j])
        })
    }

    /// The correction that starts at `i`: its length and how sure it is.
    fn cue(&self, i: usize, lexicon: &Lexicon) -> Option<(usize, Cue)> {
        let words = &self.words;
        lexicon.cues.iter().find_map(|(phrase, cue)| {
            let fits = i + phrase.len() <= words.len()
                && phrase.iter().zip(&words[i..]).all(|(p, w)| *p == w.key);
            // A "no" alone answers or turns. Between two marks it corrects.
            let alone = phrase.len() > 1
                || words[i].word.kind.is_none() && !words[i].word.drop
                || words[i].starts && words[i].ends;
            (fits && alone).then_some((phrase.len(), *cue))
        })
    }

    /// True when the word at `i` sits inside a stretch of up to eight words
    /// that is said again at once.
    fn repeated_at(&self, i: usize) -> bool {
        let words = &self.words;
        (1..=8usize).any(|len| {
            (i.saturating_sub(len - 1)..=i).any(|start| {
                start + 2 * len <= words.len()
                    && (start..start + len).all(|k| words[k].key == words[k + len].key)
            })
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
fn scopes_kept(was: &Text, now: &Text) -> bool {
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
fn counts_kept(was: &Text, now: &Text) -> bool {
    let count = |v: &[(usize, &str)], k: &str| v.iter().filter(|x| x.1 == k).count();
    let of = |t: &Text| -> Vec<_> {
        t.kinds()
            .into_iter()
            .filter(|&(_, k)| k != "think")
            .collect()
    };
    let (a, b) = (of(was), of(now));
    a.iter().all(|&(_, k)| {
        let meant = a
            .iter()
            .filter(|&&(i, x)| x == k && !was.repeated_at(i))
            .count()
            .max(1);
        count(&b, k) >= meant
    }) && b.iter().all(|&(_, k)| count(&b, k) <= count(&a, k))
}

/// The words of a sentence that carry its points, by stem.
fn content(text: &str, lexicon: &Lexicon) -> BTreeSet<String> {
    let text = Text::new(text, lexicon);
    (0..text.words.len())
        .filter(|&i| text.carries(i))
        .map(|i| stem(&text.words[i].key))
        .filter(|w| !w.is_empty())
        .collect()
}

/// A question that was asked is still asked, and never answered.
fn questions_kept(input: &str, output: &str, lexicon: &Lexicon) -> bool {
    let asked = |text: &str| -> Vec<BTreeSet<String>> {
        sentences(text)
            .into_iter()
            .filter(|s| {
                s.trim_end_matches(['"', '”', ')', ' ', '\n'])
                    .ends_with('?')
            })
            .map(|s| content(s, lexicon))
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
    let lexicon = Lexicon::of(input);
    let (was, now) = (Text::new(input, &lexicon), Text::new(output, &lexicon));
    long_enough(was.words.len(), now.words.len(), CleanupStrength::Balanced)
        && questions_kept(input, output, &lexicon)
        && (scopes_kept(&was, &now) || counts_kept(&was, &now))
}

/// The stricter test for the Default style, which cleans and never
/// rewrites: the meaning holds as above, and every word that carries what
/// was said is accounted for.
pub fn keeps_what_was_said(input: &str, output: &str) -> bool {
    keeps_meaning(
        input,
        output,
        CleanupStrength::Balanced,
        &Lexicon::of(input),
    )
}

fn keeps_meaning(input: &str, output: &str, strength: CleanupStrength, lexicon: &Lexicon) -> bool {
    let (was, now) = (Text::new(input, lexicon), Text::new(output, lexicon));
    long_enough(was.words.len(), now.words.len(), strength)
        && questions_kept(input, output, lexicon)
        && Laid::new(was, now, lexicon).is_some_and(|mut laid| laid.holds())
}

/// What became of a word of the take.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Fate {
    /// Nothing says yet why it is gone.
    Gone,
    Kept,
    /// Kept, in another place.
    Moved,
    /// It builds a sentence or is said for its sound.
    Light,
    /// A stammer, a false start or a point that is made elsewhere.
    Again,
    /// The speaker took it back.
    Back,
}

/// A take and its answer, word beside word.
struct Laid<'a> {
    was: Text,
    now: Text,
    lexicon: &'a Lexicon,
    fate: Vec<Fate>,
    /// Where each word of the take is in the answer, and the reverse.
    to: Vec<Option<usize>>,
    from: Vec<Option<usize>>,
    /// Words of the answer that need no reason, or have been given one.
    fine: Vec<bool>,
}

/// The largest take and answer laid beside each other, in pairs of words.
/// Half an hour of speech is about a third of it.
const MOST: usize = 60_000_000;

impl<'a> Laid<'a> {
    fn new(was: Text, now: Text, lexicon: &'a Lexicon) -> Option<Self> {
        let (was, now) = joined_words(was, now, lexicon);
        let (n, m) = (was.words.len(), now.words.len());
        if (n + 1).checked_mul(m + 1)? > MOST {
            return None;
        }
        let (to, from) = align(&was.words, &now.words, lexicon);
        let fate = to
            .iter()
            .map(|t| if t.is_some() { Fate::Kept } else { Fate::Gone })
            .collect();
        let fine = from.iter().map(Option::is_some).collect();
        Some(Self {
            was,
            now,
            lexicon,
            fate,
            to,
            from,
            fine,
        })
    }

    fn holds(&mut self) -> bool {
        self.loosen();
        self.typed_better();
        let free = self.taken_back();
        let moved = self.moves(&free);
        let Some(moved) = moved else { return false };
        self.stammers();
        self.light();
        self.said_again();
        self.marks_and_units();
        self.doubts();
        self.all_accounted_for()
            && self.nobody_swapped()
            && self.still_asked()
            && (!moved || scopes_kept(&self.was, &self.now))
    }

    fn gone(&self, i: usize) -> bool {
        matches!(self.fate[i], Fate::Gone)
    }

    fn kept(&self, i: usize) -> bool {
        matches!(self.fate[i], Fate::Kept | Fate::Moved)
    }

    /// Words that need a reason to be gone.
    fn weighs(&self, i: usize) -> bool {
        let w = &self.was.words[i];
        !w.number && (w.word.content() || w.word.kind.is_some())
            || w.ordinal
            || w.word.person.is_some()
    }

    /// Whether two words of the take are one word.
    fn twin(&self, a: usize, b: usize) -> bool {
        same(&self.was.words[a], &self.was.words[b], self.lexicon) > 0
    }

    /// A word that builds a sentence can meet its like by chance, in the
    /// middle of a stretch that is gone. It went with the stretch.
    fn loosen(&mut self) {
        let words = &self.was.words;
        for i in 1..words.len().saturating_sub(1) {
            let w = words[i].word;
            let light = (w.glue || w.drop) && w.kind.is_none() && w.person.is_none();
            let lost = |i: usize| self.to[i].is_none() && !words[i].word.glue;
            if light && lost(i - 1) && lost(i + 1) {
                if let Some(j) = self.to[i].take() {
                    self.from[j] = None;
                    self.fate[i] = Fate::Gone;
                    self.fine[j] = false;
                }
            }
        }
    }

    /// "Recieve" and "occured": two letters the wrong way round, or one
    /// letter too few or too many beside its like.
    fn typed_better(&mut self) {
        for j in 0..self.now.words.len() {
            if self.fine[j] || !self.now.carries(j) || self.now.words[j].number {
                continue;
            }
            let (from, to) = self.around(j);
            let typo = (from..to).find(|&i| {
                self.gone(i)
                    && self.was.carries(i)
                    && !self.was.words[i].cap
                    && self.lexicon.tongue.code != "it"
                    && mistyped(&self.was.words[i].key, &self.now.words[j].key)
            });
            if let Some(i) = typo {
                self.fate[i] = Fate::Kept;
                self.to[i] = Some(j);
                self.from[j] = Some(i);
                self.fine[j] = true;
            }
        }
    }

    /// The words of the take between the ones that the neighbours of `j`
    /// were found at.
    fn around(&self, j: usize) -> (usize, usize) {
        let placed = |j: &usize| self.from[*j].filter(|i| self.fate[*i] == Fate::Kept);
        let from = (0..j).rev().find_map(|j| placed(&j)).map_or(0, |i| i + 1);
        let to = (j + 1..self.now.words.len())
            .find_map(|j| placed(&j))
            .unwrap_or(self.was.words.len());
        (from, to.max(from))
    }

    /// What a spoken correction took back. Returns the words that stand
    /// after one: they may take the place of what is gone.
    fn taken_back(&mut self) -> Vec<bool> {
        let n = self.was.words.len();
        let mut free = vec![false; n];
        let mut i = 0;
        while i < n {
            let found = self
                .was
                .cue(i, self.lexicon)
                .filter(|(len, _)| (i..i + len).all(|k| self.gone(k)));
            let Some((len, cue)) = found else {
                i += 1;
                continue;
            };
            self.take_back(i, i + len, cue, &mut free);
            i += len;
        }
        free
    }

    fn take_back(&mut self, cue_from: usize, cue_to: usize, cue: Cue, free: &mut [bool]) {
        let words = &self.was.words;
        let n = words.len();
        // The sentence the correction belongs to, and the one before it
        // where the speaker stopped first.
        let mut opens = (0..cue_from).rev().find(|&i| words[i].opens).unwrap_or(0);
        if words[cue_from].opens && cue_from > 0 {
            let before = cue_from - 1;
            opens = (0..=before).rev().find(|&i| words[i].opens).unwrap_or(0);
        }
        let reach = match cue {
            Cue::Scratch => 18,
            Cue::Strong => 9,
            Cue::Weak => 6,
        };
        let from = opens.max(cue_from.saturating_sub(reach));
        let mut back = Vec::new();
        for i in (from..cue_from).rev() {
            if self.gone(i) {
                back.push(i);
            } else if cue == Cue::Weak && !words[i].word.glue {
                break;
            }
        }
        let until = (cue_to..n)
            .find(|&i| words[i].opens && i > cue_to)
            .unwrap_or(n);
        // What is said instead, whether it stayed there or took the place of
        // what is gone.
        let left = |i: usize| {
            self.kept(i)
                || self.now.words.iter().enumerate().any(|(j, w)| {
                    !self.fine[j] && same(&words[i], w, self.lexicon) > 0 && w.word.content()
                })
        };
        let instead: Vec<usize> = (cue_to..until)
            .filter(|&i| (words[i].word.content() || words[i].word.kind.is_some()) && left(i))
            .collect();
        let first = (cue_to..until).find(|&i| words[i].word.content() || words[i].number);
        let answered = first.is_some_and(|i| instead.contains(&i));
        // "Monday, sorry, Tuesday too" wants both days.
        let further = cue != Cue::Scratch
            && (cue_to..until)
                .take(6)
                .any(|i| words[i].word.adding && self.kept(i));
        // "I can't do Monday, sorry, Tuesday" turns down one and offers the
        // other.
        let refused = cue == Cue::Weak
            && (opens..cue_from)
                .any(|i| self.kept(i) && matches!(words[i].word.kind, Some("not" | "never")));
        let heavy: Vec<usize> = back.iter().copied().filter(|&i| self.weighs(i)).collect();
        let turned = heavy.iter().any(|&i| {
            words[i]
                .word
                .kind
                .is_some_and(|k| !instead.iter().any(|&j| words[j].word.kind == Some(k)))
        });
        let new = |i: usize, all: &[usize]| {
            words[i].word.content() && !all.iter().any(|&j| self.twin(i, j))
        };
        let lost = heavy.iter().filter(|&&i| new(i, &instead)).count();
        let given = instead.iter().filter(|&&i| new(i, &heavy)).count();
        let numbers = |list: &[usize]| list.iter().filter(|&&i| words[i].number).count();
        let fair = lost <= given.max(1)
            && (numbers(&heavy) == 0 || numbers(&instead) > 0 || lost <= 1)
            || cue == Cue::Scratch;
        let nothing = heavy.is_empty() && !back.iter().any(|&i| words[i].number);
        if !answered || further || refused || turned || !fair || nothing && back.is_empty() {
            return;
        }
        for i in back.into_iter().chain(cue_from..cue_to) {
            self.fate[i] = Fate::Back;
        }
        free[cue_to..until.min(cue_to + 10)].fill(true);
    }

    /// Words that are in the answer in another place. One stretch of a
    /// sentence may move, with the word that says where it goes, and nothing
    /// may trade places. `None` where something did.
    fn moves(&mut self, free: &[bool]) -> Option<bool> {
        if self.lexicon.tongue.code.is_empty() {
            return Some(false);
        }
        let mut last: HashMap<usize, (usize, usize)> = HashMap::new();
        let mut any = false;
        for j in 0..self.now.words.len() {
            let w = &self.now.words[j];
            // A word that turns a meaning or says where something goes may
            // move only with the word it stands before.
            let leads = w.word.kind.is_some() || self.lexicon.prep(&w.key).is_some();
            if self.fine[j] || !(w.word.content() || w.word.kind.is_some()) {
                continue;
            }
            let (from, _) = self.around(j);
            let place = (0..self.was.words.len())
                .filter(|&i| {
                    (self.gone(i) || self.fate[i] == Fate::Back && free[i])
                        && same(&self.was.words[i], w, self.lexicon) > 0
                        && (!leads || self.before_the_same(i, j))
                })
                .min_by_key(|&i| i.abs_diff(from));
            let Some(i) = place else { continue };
            let plain = w.number && !self.was.words[i].ordinal;
            self.fate[i] = Fate::Moved;
            self.to[i] = Some(j);
            self.from[j] = Some(i);
            self.fine[j] = true;
            if free[i] || plain {
                continue;
            }
            any = true;
            let goes_on = last
                .get(&w.sentence)
                .is_none_or(|&(a, b)| i > a && i <= a + 4 && j <= b + 4);
            if !goes_on || !self.may_move(i, j) {
                return None;
            }
            last.insert(w.sentence, (i, j));
        }
        if any {
            for j in 0..self.now.words.len() {
                let Some(i) = self.from[j] else { continue };
                let counted = last.contains_key(&self.now.words[j].sentence);
                if counted && self.now.carries(j) && !free[i] {
                    let (a, b) = (self.leads(&self.was, i), self.leads(&self.now, j));
                    if a.is_some() && b.is_some() && a != b {
                        return None;
                    }
                }
            }
        }
        Some(any)
    }

    fn before_the_same(&self, i: usize, j: usize) -> bool {
        let next = |text: &Text, at: usize| (at + 1..text.words.len()).find(|&k| text.carries(k));
        match (next(&self.was, i), next(&self.now, j)) {
            (Some(a), Some(b)) => same(&self.was.words[a], &self.now.words[b], self.lexicon) > 0,
            _ => false,
        }
    }

    /// A name never passes another name, nor an "I" or a "you": who does what
    /// would change.
    fn may_move(&self, i: usize, j: usize) -> bool {
        let who = |k: usize| self.was.words[k].cap || self.was.words[k].word.person.is_some();
        !self.was.words[i].cap
            || (0..self.was.words.len())
                .filter(|&k| k != i && who(k))
                .all(|k| self.to[k].is_none_or(|at| (k < i) == (at < j)))
    }

    /// The word that says where the one at `i` goes: "to the station".
    fn leads(&self, text: &Text, i: usize) -> Option<u8> {
        (i.saturating_sub(3)..i)
            .rev()
            .take_while(|&k| !text.words[k].ends && !text.carries(k))
            .find_map(|k| self.lexicon.prep(&text.words[k].key))
    }

    /// "We, we need" and "the reason the, the reason".
    fn stammers(&mut self) {
        for i in 0..self.was.words.len() {
            if self.gone(i) && self.was.repeated_at(i) {
                self.fate[i] = Fate::Again;
            }
        }
        for phrase in &self.lexicon.tics {
            for i in 0..self.was.words.len().saturating_sub(phrase.len() - 1) {
                let all = i..i + phrase.len();
                if all.clone().all(|k| self.gone(k))
                    && phrase
                        .iter()
                        .zip(&self.was.words[all.clone()])
                        .all(|(p, w)| *p == w.key)
                {
                    self.fate[all].fill(Fate::Light);
                }
            }
        }
    }

    fn light(&mut self) {
        for i in 0..self.was.words.len() {
            let w = &self.was.words[i];
            let apart = w.word.aside
                && w.starts
                && (w.ends || w.opens || i + 1 < self.was.words.len() && self.gone(i + 1));
            // An article that is as often a number is left to the numbers.
            let light = (w.word.glue || w.word.drop || apart)
                && w.word.kind.is_none()
                && w.word.person.is_none();
            if self.gone(i) && light {
                self.fate[i] = Fate::Light;
            }
        }
    }

    /// Stretches that are gone because what they say is said elsewhere, or
    /// because they were begun and given up.
    fn said_again(&mut self) {
        let n = self.was.words.len();
        let why = [
            Self::made_elsewhere,
            Self::given_up,
            Self::broken_off,
            Self::or_if,
        ];
        let mut from = 0;
        while from < n {
            if self.kept(from) {
                from += 1;
                continue;
            }
            let (mut start, mut to) = (from, (from..n).find(|&i| self.kept(i)).unwrap_or(n));
            let end = to;
            // Of a point made twice, the answer may have been laid beside
            // the first half of one telling and the second half of the other.
            // Each step hands one word back to the first telling.
            for _ in 0..=end - from {
                let heavy: Vec<usize> = (start..to)
                    .filter(|&i| self.gone(i) && self.weighs(i))
                    .collect();
                if heavy.is_empty() || why.iter().any(|f| f(self, start, to, &heavy)) {
                    for i in heavy {
                        self.fate[i] = Fate::Again;
                    }
                    break;
                }
                let Some((a, b)) = self.hand_back(start, to) else {
                    break;
                };
                (start, to) = (a, b);
            }
            from = to.max(end);
        }
    }

    /// Lay the answer beside the first word that is gone instead of its twin
    /// after the gap. Returns the gap as it is then.
    fn hand_back(&mut self, from: usize, to: usize) -> Option<(usize, usize)> {
        let counts = |i: &usize| self.weighs(*i) || self.was.words[*i].number;
        let first = (from..to).filter(|&i| self.gone(i)).find(counts)?;
        let next = (to..self.was.words.len()).find(counts)?;
        if !self.kept(next) || !self.twin(first, next) {
            return None;
        }
        let at = self.to[next].take()?;
        self.fate[next] = Fate::Gone;
        self.fate[first] = Fate::Kept;
        self.to[first] = Some(at);
        self.from[at] = Some(first);
        Some((first + 1, next + 1))
    }

    /// Every point of the stretch is still there, in the same order, close
    /// together, and turned the same way.
    fn made_elsewhere(&self, from: usize, to: usize, heavy: &[usize]) -> bool {
        let words = &self.was.words;
        let points: Vec<usize> = heavy
            .iter()
            .copied()
            .filter(|&i| words[i].word.person.is_none())
            .collect();
        let twins: Vec<Vec<usize>> = points
            .iter()
            .map(|&i| {
                (0..words.len())
                    .filter(|&k| self.kept(k) && self.twin(i, k))
                    .collect()
            })
            .collect();
        // "The reason it fails" and "every single one" add nothing to a
        // point that is made elsewhere.
        let real: Vec<usize> = (0..points.len())
            .filter(|&k| !(twins[k].is_empty() && words[points[k]].word.hollow))
            .collect();
        if real.is_empty() || real.iter().any(|&k| twins[k].is_empty()) {
            return false;
        }
        if !real.iter().any(|&k| words[points[k]].word.content()) {
            return false;
        }
        // A word that turns a meaning went with what it turned.
        let turned = real.iter().all(|&k| {
            let i = points[k];
            words[i].word.kind.is_none() || {
                let next = (i + 1..words.len())
                    .take_while(|&j| !words[j - 1].ends)
                    .find(|&j| words[j].word.content());
                next.is_none_or(|j| j < to)
            }
        });
        // "The red window" is not said by "the red door".
        let beside = |i: usize, near: usize, step: isize| {
            let mark = if step < 0 { near } else { i };
            words[mark].ends
                || !self.kept(near)
                || !words[near].word.content()
                || twins[points.iter().position(|&p| p == i).unwrap_or(0)]
                    .iter()
                    .any(|&t| {
                        // The next word that carries a point: "arrive on
                        // Tuesday" says what "arrives Tuesday" does.
                        let mut at = t;
                        while let Some(k) = at.checked_add_signed(step).filter(|k| *k < words.len())
                        {
                            if words[k].word.content() || words[k].word.kind.is_some() {
                                return self.twin(k, near);
                            }
                            at = k;
                        }
                        false
                    })
        };
        let (first, last) = (points[0], points[points.len() - 1]);
        if !turned
            || first == from
                && from > 0
                && words[first].word.content()
                && !beside(first, from - 1, -1)
            || last + 1 == to
                && to < words.len()
                && words[last].word.content()
                && !beside(last, to, 1)
        {
            return false;
        }
        twins[real[0]].iter().any(|&start| {
            let mut at = start;
            real[1..]
                .iter()
                .all(|&k| match twins[k].iter().find(|&&t| t > at) {
                    Some(&t) => {
                        at = t;
                        true
                    }
                    None => false,
                })
                && at - start <= 4 * real.len() + 8
        })
    }

    /// "We should order the, we should pick up the chairs": a start that
    /// stops on a word no sentence stops on, and is begun again at once.
    fn given_up(&self, from: usize, to: usize, heavy: &[usize]) -> bool {
        let words = &self.was.words;
        let lost = heavy
            .iter()
            .filter(|&&i| {
                words[i].word.content()
                    && !(0..words.len()).any(|k| self.kept(k) && self.twin(i, k))
            })
            .count();
        let last = words[to - 1].word;
        let hangs = !last.content() && !last.drop && !words[to - 1].number;
        let again = to + 1 < words.len()
            && to - from >= 3
            && (0..2).all(|k| words[from + k].key == words[to + k].key);
        words[from].starts
            && hangs
            && again
            && lost <= 1
            && heavy.iter().all(|&i| !words[i].cap && !words[i].number)
    }

    /// "We should. For the beta we should add": a start that says nothing
    /// yet, stops at a mark and comes again word for word.
    fn broken_off(&self, from: usize, to: usize, heavy: &[usize]) -> bool {
        let words = &self.was.words;
        let bare = heavy
            .iter()
            .all(|&i| !words[i].word.content() && !words[i].number);
        let len = to - from;
        bare && len >= 2
            && words[from].starts
            && words[to - 1].ends
            && heavy.iter().any(|&i| words[i].word.person.is_some())
            && (to..words.len().saturating_sub(len - 1)).any(|at| {
                (0..len).all(|k| words[at + k].key == words[from + k].key && self.kept(at + k))
            })
    }

    /// "If it is the driver or if it's us" needs one "if".
    fn or_if(&self, from: usize, _: usize, heavy: &[usize]) -> bool {
        let words = &self.was.words;
        let or = |i: usize| {
            matches!(
                words[i].key.as_str(),
                "or" | "oder" | "o" | "ou" | "of" | "albo" | "lub" | "eller"
            )
        };
        heavy.iter().all(|&i| words[i].word.kind == Some("if"))
            && from > 0
            && or(from - 1)
            && (0..from).any(|k| {
                self.kept(k)
                    && words[k].word.kind == Some("if")
                    && words[k].sentence == words[from].sentence
            })
    }

    /// "Dot" is there in "a.com", and "dollars" where the sign is.
    fn marks_and_units(&mut self) {
        for i in 0..self.was.words.len() {
            if !self.gone(i) {
                continue;
            }
            let sign = match self.was.words[i].key.as_str() {
                "dot" | "point" | "punkt" | "punto" | "ponto" | "kropka" => '.',
                "at" | "arroba" => '@',
                "slash" | "barra" => '/',
                "dash" | "hyphen" | "bindestrich" | "tiret" | "guion" => '-',
                "underscore" | "unterstrich" => '_',
                "hashtag" => '#',
                "plus" => '+',
                _ => continue,
            };
            let next = (i + 1..self.was.words.len()).find_map(|k| self.to[k]);
            if next.is_some_and(|j| self.now.words[j].joined == Some(sign)) {
                self.fate[i] = Fate::Light;
            }
        }
    }

    /// "I think we should probably go" may lose one of its two doubts.
    fn doubts(&mut self) {
        let doubt = |k: Option<&str>| matches!(k, Some("maybe" | "probably" | "think"));
        for i in 0..self.was.words.len() {
            let w = &self.was.words[i];
            if self.gone(i)
                && w.word.kind == Some("think")
                && (0..self.was.words.len()).any(|k| {
                    self.kept(k)
                        && self.was.words[k].sentence == w.sentence
                        && doubt(self.was.words[k].word.kind)
                })
            {
                self.fate[i] = Fate::Light;
                if i > 0 && self.gone(i - 1) && self.was.words[i - 1].word.person.is_some() {
                    self.fate[i - 1] = Fate::Light;
                }
            }
        }
    }

    /// Whether the person is still spoken of in the sentence around `i`.
    fn still_named(&self, i: usize, person: u8) -> bool {
        let near = |k: usize| self.to[k].map(|j| self.now.words[j].sentence);
        let before = (0..i).rev().find_map(near);
        let after = (i + 1..self.was.words.len()).find_map(near);
        self.now.words.iter().any(|w| {
            w.word.person == Some(person)
                && (Some(w.sentence) == before || Some(w.sentence) == after)
        })
    }

    fn all_accounted_for(&self) -> bool {
        let lost = (0..self.was.words.len()).any(|i| {
            let w = &self.was.words[i];
            self.gone(i)
                && self.weighs(i)
                && !(w.word.kind.is_none() && w.word.person.is_some_and(|p| self.still_named(i, p)))
        });
        if lost {
            return false;
        }
        (0..self.now.words.len()).all(|j| {
            let w = &self.now.words[j];
            let said = |like: &dyn Fn(&Token) -> bool| self.was.words.iter().any(like);
            self.fine[j]
                // Numbers have a check of their own.
                || w.number && !w.ordinal
                || w.word.unit && said(&|t| t.key == w.key)
                || w.word.kind.is_none()
                    && match w.word.person {
                        Some(p) => said(&|t| t.word.person == Some(p)),
                        None => w.word.glue || w.word.drop && said(&|t| t.key == w.key),
                    }
        })
    }

    /// Between two words that stayed, "he" may not have become "she", "is"
    /// not "was" and "to" not "from".
    fn nobody_swapped(&self) -> bool {
        let anchors: Vec<(usize, usize)> = (0..self.was.words.len())
            .filter(|&i| self.fate[i] == Fate::Kept)
            .filter_map(|i| Some((i, self.to[i]?)))
            .collect();
        let ends = (self.was.words.len(), self.now.words.len());
        let mut from = (0, 0);
        for (i, j) in anchors.into_iter().chain([ends]) {
            let gone: Vec<&Token> = (from.0..i)
                .filter(|&k| matches!(self.fate[k], Fate::Gone | Fate::Light))
                .map(|k| &self.was.words[k])
                .collect();
            let came: Vec<&Token> = (from.1..j)
                .filter(|&k| self.from[k].is_none())
                .map(|k| &self.now.words[k])
                .collect();
            from = (i + 1, j + 1);
            if gone.is_empty() || came.is_empty() {
                continue;
            }
            // "He has her" for "she has him" holds the same two and has
            // them the other way round.
            let traded = |of: &dyn Fn(&Token) -> Option<usize>| {
                let mut old = gone.iter().filter_map(|t| of(t)).peekable();
                old.peek().is_some()
                    && !came
                        .iter()
                        .filter_map(|t| of(t))
                        .all(|n| old.any(|o| o == n))
            };
            if traded(&|t| t.word.person.map(usize::from)) {
                return false;
            }
            for group in &self.lexicon.groups {
                if traded(&|t| group.iter().position(|words| words.contains(&&t.key[..]))) {
                    return false;
                }
            }
        }
        true
    }

    /// "Can we" that comes back as "we can" was a question.
    fn still_asked(&self) -> bool {
        let words = &self.was.words;
        (0..words.len()).all(|i| {
            let first = words[i].opens || i > 0 && !self.kept(i - 1) && words[i - 1].opens;
            let subject = |t: &Token| {
                t.word.person.is_some() || matches!(t.key.as_str(), "it" | "they" | "es" | "il")
            };
            if !first
                || !(words[i].word.kind.is_some() || words[i].word.glue)
                || i + 1 >= words.len()
                || !subject(&words[i + 1])
            {
                return true;
            }
            let Some(j) = self.to[i].filter(|j| *j > 0) else {
                return true;
            };
            let before = &self.now.words[j - 1];
            let turned = before.word.person == words[i + 1].word.person && subject(before);
            !turned || self.asks(j)
        })
    }

    fn asks(&self, j: usize) -> bool {
        self.now.words[j..]
            .iter()
            .find(|w| w.ends)
            .is_some_and(|w| w.asks)
    }
}

/// How much two words being one is worth, and 0 where they are two.
fn same(a: &Token, b: &Token, lexicon: &Lexicon) -> u32 {
    if a.key == b.key {
        return if a.word.kind.is_some() || a.word.content() || a.number {
            12
        } else if a.word.person.is_some() {
            6
        } else {
            4
        };
    }
    if a.number || b.number {
        return 0;
    }
    match (a.word.kind, b.word.kind) {
        // Where the verb says who is meant, another form is somebody else.
        (Some(p), Some(q)) if p == q && !lexicon.tongue.bare_verbs => 11,
        (None, None)
            if a.word.content()
                && b.word.content()
                && !a.word.unit
                && !b.word.unit
                && lexicon.same_stem(&a.key, &b.key) =>
        {
            10
        }
        (p, q) if p == q && lexicon.same_letters(&a.key, &b.key) => 9,
        _ => 0,
    }
}

type Places = Vec<Option<usize>>;

/// The pairing of two texts that keeps the most, in order. Of a word that
/// was said twice, the later one is the one that was meant.
fn align(was: &[Token], now: &[Token], lexicon: &Lexicon) -> (Places, Places) {
    let (n, m) = (was.len(), now.len());
    let (mut to, mut from) = (vec![None; n], vec![None; m]);
    // Words that open with other letters are never one word, and most pairs
    // of a long take end here.
    let head = |t: &Token| t.key.chars().next();
    let heads: (Vec<_>, Vec<_>) = (
        was.iter().map(head).collect(),
        now.iter().map(head).collect(),
    );
    let mut row = vec![0u32; m + 1];
    let mut steps = vec![0u8; n * m];
    for i in 0..n {
        let mut corner = 0;
        for j in 0..m {
            let above = row[j + 1];
            let best = above.max(row[j]);
            let alike = heads.0[i] == heads.1[j] || was[i].word.kind.is_some();
            let gain = if alike {
                same(&was[i], &now[j], lexicon)
            } else {
                0
            };
            let (value, step) = if gain > 0 && corner + gain >= best {
                (corner + gain, 0)
            } else if above >= row[j] {
                (above, 1)
            } else {
                (row[j], 2)
            };
            steps[i * m + j] = step;
            corner = above;
            row[j + 1] = value;
        }
    }
    let (mut i, mut j) = (n, m);
    while i > 0 && j > 0 {
        match steps[(i - 1) * m + j - 1] {
            0 => {
                (i, j) = (i - 1, j - 1);
                (to[i], from[j]) = (Some(j), Some(i));
            }
            1 => i -= 1,
            _ => j -= 1,
        }
    }
    (to, from)
}

/// "Back up drive" and "backup drive", "Projekt Plan" and "Projektplan": a
/// word one text writes as two is one word in both.
fn joined_words(was: Text, now: Text, lexicon: &Lexicon) -> (Text, Text) {
    fn join(list: Vec<Token>, other: &BTreeSet<String>) -> Vec<Token> {
        let mut out: Vec<Token> = Vec::with_capacity(list.len());
        for token in list {
            out.push(token);
            for len in [3, 2] {
                if out.len() < len {
                    continue;
                }
                let part = &out[out.len() - len..];
                let whole =
                    part.iter().all(|t| !t.number) && part[..len - 1].iter().all(|t| !t.ends);
                let key: String = part.iter().map(|t| t.key.as_str()).collect();
                if whole && key.chars().count() >= 4 && other.contains(&key) {
                    let ends = part[len - 1].ends;
                    let asks = part[len - 1].asks;
                    out.truncate(out.len() - len + 1);
                    let first = out.last_mut().unwrap();
                    first.key = key;
                    first.word = Default::default();
                    (first.ends, first.asks) = (ends, asks);
                    break;
                }
            }
        }
        out
    }
    let keys = |t: &Text| -> BTreeSet<String> { t.words.iter().map(|w| w.key.clone()).collect() };
    let (a, b) = (keys(&was), keys(&now));
    let only = |x: &BTreeSet<String>, y: &BTreeSet<String>| x.difference(y).cloned().collect();
    let (new, old): (BTreeSet<String>, BTreeSet<String>) = (only(&b, &a), only(&a, &b));
    (
        Text::from(join(was.words, &new), lexicon),
        Text::from(join(now.words, &old), lexicon),
    )
}

/// Whether the second word is the first with a slip of the keys repaired.
fn mistyped(typed: &str, meant: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (typed.chars().collect(), meant.chars().collect());
    if a.len().min(b.len()) < 4 || a[0] != b[0] {
        return false;
    }
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    if a.len() == b.len() {
        return same + 1 < a.len()
            && a[same] == b[same + 1]
            && a[same + 1] == b[same]
            && a[same + 2..] == b[same + 2..];
    }
    let (short, long) = if a.len() < b.len() {
        (&a, &b)
    } else {
        (&b, &a)
    };
    long.len() == short.len() + 1
        && long[same] == long[same - 1]
        && long[same + 1..] == short[same..]
}

/// Whether a cleanup kept the take's numbers: each one it has was said, in
/// the order it was said, and each one said is still there. A number may go
/// only where the speaker took it back in the next breath ("at 3, no, 4") or
/// said the same thing of it again. "Three" and "3" are one number.
pub fn numbers_kept(original: &str, cleaned: &str) -> bool {
    same_numbers(original, cleaned, &Lexicon::of(original))
}

fn same_numbers(original: &str, cleaned: &str, lexicon: &Lexicon) -> bool {
    struct Number {
        word: usize,
        value: String,
        /// "One" and "first" are as often pronouns and openers as numbers.
        soft: bool,
    }
    let numbers = |text: &Text| -> Vec<Number> {
        text.words
            .iter()
            .enumerate()
            .filter(|(_, t)| t.number || t.one)
            .map(|(word, t)| Number {
                word,
                value: t.key.strip_prefix('#').unwrap_or("1").to_owned(),
                soft: t.ordinal || t.one,
            })
            .collect()
    };
    let text = Text::new(original, lexicon);
    let (was, now) = (numbers(&text), numbers(&Text::new(cleaned, lexicon)));
    let words = &text.words;
    let counted = |n: &Number| {
        words
            .get(n.word + 1)
            .filter(|w| w.word.content() && !w.number)
            .map(|w| stem(&w.key))
    };
    // Taken back: the stretch that holds the number is at once repeated, or
    // a word that corrects follows it and gives another number.
    let taken_back = |n: &Number| {
        text.repeated_at(n.word)
            || (n.word + 1..words.len().min(n.word + 10)).any(|j| {
                let Some((len, cue)) = text.cue(j, lexicon) else {
                    return false;
                };
                // "Six bottles of water, no, eight bottles of water".
                let whole = |m: &Number| {
                    let after = words[n.word + 1..j].iter();
                    m.word == j + len
                        && after
                            .zip(words.get(m.word + 1..).unwrap_or_default())
                            .filter(|(a, b)| a.key == b.key)
                            .count()
                            == j - n.word - 1
                };
                was.iter().filter(|m| m.word > j).any(|m| match cue {
                    Cue::Strong | Cue::Scratch => m.word <= j + 12,
                    Cue::Weak => j <= n.word + 3 && m.word <= j + 5 || whole(m),
                })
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
    judged(said, answer, strength, &Lexicon::of(said))
}

fn judged(said: &str, answer: &str, strength: CleanupStrength, lexicon: &Lexicon) -> bool {
    !answer.trim().is_empty()
        && same_numbers(said, answer, lexicon)
        && keeps_meaning(said, answer, strength, lexicon)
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

/// After an explicit negative verdict, salvage only independent sentences.
/// A split, a join, a tie, or another doubt in the finished text means
/// we cannot safely isolate the disputed wording.
pub(crate) fn restore_doubts(
    source: &str,
    draft: &str,
    verdict: &str,
    clear: impl Fn(&str, &str) -> bool,
) -> Option<String> {
    let line = verdict.trim();
    if line.lines().count() != 1
        || line.split_whitespace().next_back() != Some("REJECT")
        || line.contains("PASS")
    {
        return None;
    }
    let (old, new) = (sentences(source), sentences(draft));
    if old.len() != new.len() || !(3..=200).contains(&old.len()) {
        return None;
    }
    let lex = Lexicon::of(source);
    let sets = |rows: &[&str]| rows.iter().map(|s| content(s, &lex)).collect::<Vec<_>>();
    let (a, b) = (sets(&old), sets(&new));
    let unique = |s: &BTreeSet<String>, all: &[BTreeSet<String>], i: usize| {
        let score = |other: &BTreeSet<String>| s.intersection(other).count();
        let best = score(&all[i]);
        best > 0
            && best * 2 >= s.len()
            && all
                .iter()
                .enumerate()
                .all(|(j, t)| j == i || score(t) < best)
    };
    let mut out = String::with_capacity(draft.len());
    let mut restored = 0;
    for (i, (&was, &now)) in old.iter().zip(&new).enumerate() {
        if clear(was.trim(), now.trim()) {
            out.push_str(now);
        } else {
            restored += 1;
            if restored * 3 > old.len() || !unique(&a[i], &b, i) || !unique(&b[i], &a, i) {
                return None;
            }
            out.push_str(was.trim_end());
            out.push_str(&now[now.trim_end().len()..]);
        }
    }
    (restored > 0 && clear(source, &out)).then_some(out)
}

/// The answer with only its faulty sentences put back as they were said.
///
/// Each sentence of the take is paired with the one that carries its points
/// on. A pair that fails the checks keeps the speaker's words, a sentence the
/// model dropped returns, and one it made up goes. The result must then pass
/// as a whole, so nothing is used on the strength of its parts alone.
pub(super) fn patched(said: &str, answer: &str, strength: CleanupStrength) -> Option<String> {
    patch_with(said, answer, |a, b, lexicon| {
        judged(a, b, strength, lexicon)
    })
}

pub(super) fn patch_with(
    said: &str,
    answer: &str,
    valid: impl Fn(&str, &str, &Lexicon) -> bool,
) -> Option<String> {
    let (was, now) = (sentences(said), sentences(answer));
    if was.len() < 2 || was.len() > 200 || now.len() > 200 {
        return None;
    }
    // The language of the whole take: one short sentence may not show it.
    let lexicon = Lexicon::of(said);
    let of = |list: &[&str]| -> Vec<_> { list.iter().map(|s| content(s, &lexicon)).collect() };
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
        let good = valid(&old, &new, &lexicon);
        add(if good { &new } else { &old });
        at = to + 1;
    }
    was[at..].iter().for_each(|s| add(s));
    let out = out.trim().to_owned();
    valid(said, &out, &lexicon).then_some(out)
}

/// Apply the same semantic checks to a rewrite, with a diagnostic for Edit
/// and the offline comparison. Never fall back to counting negations alone.
pub(super) fn check(
    old: &str,
    new: &str,
    strength: CleanupStrength,
    lexicon: &Lexicon,
) -> Result<(), &'static str> {
    if new.trim().is_empty() || new.contains('\0') {
        return Err("Return the full replacement");
    }
    if !same_numbers(old, new, lexicon) {
        return Err("Keep every number, date, time and unit with its original item");
    }
    if !questions_kept(old, new, lexicon) {
        return Err("Keep each question as a question, with no answer");
    }
    let (was, now) = (Text::new(old, lexicon), Text::new(new, lexicon));
    // Adding a comma can end a clause. Where the words are identical
    // and in order, do not mistake punctuation for a moved condition.
    if !was
        .words
        .iter()
        .map(|w| &w.key)
        .eq(now.words.iter().map(|w| &w.key))
        && !scopes_kept(&was, &now)
    {
        return Err("Keep negations, conditions and uncertainty with the same words");
    }
    if !long_enough(was.words.len(), now.words.len(), strength)
        || !Laid::new(was, now, lexicon).is_some_and(|mut pair| pair.holds())
    {
        return Err("Keep all names, details and requests. Stay closer to the original wording");
    }
    Ok(())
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
