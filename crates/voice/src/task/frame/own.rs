//! Whether a text is the person's own. It is where it is all they said behind
//! the few words that say to whom and where: "tell Anna in Slack that". Any
//! other cut may turn it round, so it is shown: "I agree" is not what "that I
//! agree in principle" asks for.
//!
//! And it is where the place shows whom it is for. No list has the names of
//! people, so any word around a text that is not known to be something else
//! may be one. What neither the field nor its window shows is asked about.
use super::parts::{tokens, Request, Token};
use super::words::{is as listed, *};
use crate::desktop::app_key;
use std::ops::Range;

/// What is known of a place a text goes to.
pub struct Goes<'a> {
    pub field: &'a str,
    pub app: &'a str,
    /// The window as a question names it. Whom a talk is with often stands
    /// there alone.
    pub window: &'a str,
    /// It only looks for something, and tells it to nobody.
    pub search: bool,
}
/// Whether a field is there to search with. "Message to the search team" has
/// the word as well, so it has to stand at one end, as the hands have it, and
/// in "Message #search" that is the name of a channel.
pub fn search_box(name: &str) -> bool {
    let words = fold(name);
    let searches = |w: Option<&String>| w.is_some_and(|w| listed(w, SEARCHES));
    let letter = name.contains(['#', '@']) || words.iter().any(|w| listed(w, LETTER));
    searches(words.first())
        || words.len() <= 4 && !letter && searches(words.last())
        || spaceless(name) && any(name, SEARCHES)
}

fn is(token: &Token, list: &[&str]) -> bool {
    patterns(list).any(|p| p == token.fold)
}
/// The same words with the same signs between them. The sign behind the last
/// one is nobody's.
fn same(a: &[Token], b: &[Token]) -> bool {
    let last = a.len().saturating_sub(1);
    a.len() == b.len()
        && a.iter().zip(b).enumerate().all(|(n, (a, b))| {
            let asks = |t: &Token| matches!(t.after, Some('?' | '？'));
            a.text == b.text && (a.after == b.after || n == last && asks(a) == asks(b))
        })
}

/// Whether `text` is theirs, whole, for this place. `said` is the request with
/// the apps it names.
pub fn is_theirs(said: &Request, own: usize, text: &str, to: &Goes) -> bool {
    let (all, wanted) = (&said.tokens[..own], tokens(text));
    if wanted.is_empty() || wanted.len() > all.len() {
        return false;
    }
    let around = Around::of(said, all, to);
    let shown = &around.shown;
    // A text in quotes says by itself where it begins and ends.
    let quoted = (0..=all.len() - wanted.len()).find(|&at| {
        let end = at + wanted.len();
        let quote = all[at].quote;
        let other = |k: Option<&Token>| k.is_none_or(|t| t.quote != quote);
        quote != 0
            && all[at..end].iter().all(|t| t.quote == quote)
            && other(at.checked_sub(1).and_then(|k| all.get(k)))
            && other(all.get(end))
            && same(&all[at..end], &wanted)
    });
    if let Some(at) = quoted {
        let end = at + wanted.len();
        return goes_there(said, all, at, end, to) && around.sends(at..end, to);
    }
    // It goes to the end, or to where they say whom and where it is for.
    let cases = has_cases(all);
    let place = all.iter().enumerate().rev().take_while(|(at, t)| {
        // The title of a window has words of all kinds. There only a name says
        // where a text ends.
        let name = shown[*at] && (t.large || in_field(t, to, cases));
        is(t, TOWARDS) || is(t, ARTICLES) || in_app(said, *at) || name
    });
    let least = (all.len() - place.count()).max(wanted.len());
    (least..=all.len()).rev().any(|end| {
        let from = end - wanted.len();
        let (head, text) = (&all[..from], &all[from..end]);
        // "Write Anna" says who and not what.
        let who = from == 1 && !to.search && all[1..].iter().all(|t| t.large);
        let clause = head.last().is_some_and(|t| is(t, MARKS));
        !who && (same(text, &wanted) || clause && turned(text, &wanted))
            && text[0].quote == 0
            && begins(said, head, shown, to).is_some_and(|who| {
                // "In Slack write hello to Anna": that may be all of it.
                let whole = who > 0 || to.search || !around.says_whom(from..end);
                whole && ends(said, all, from, end, who, shown)
            })
            && goes_there(said, all, from, end, to)
            && around.sends(from..end, to)
            && !(end < all.len() && around.ends_with_a_name(from..end))
    })
}
fn in_app(said: &Request, at: usize) -> bool {
    said.apps.iter().any(|a| (a.from..a.to).contains(&at))
}
/// The words of a field that may be a name.
fn telling(field: &str) -> impl Iterator<Item = String> {
    let known = |w: &String| !patterns(FIELDS).any(|f| f == w);
    fold(field).into_iter().filter(known)
}
/// Whether the field goes by this word.
fn in_field(token: &Token, to: &Goes, cases: bool) -> bool {
    telling(to.field).any(|w| goes_by(token, &w, cases))
}
/// Whether a name may have an ending in the language of a request.
fn has_cases(all: &[Token]) -> bool {
    all.iter().any(|t| t.quote == 0 && listed(&t.fold, CASES))
}

/// What stands around a text, and which of it the place shows.
struct Around<'a> {
    said: &'a Request,
    all: &'a [Token],
    /// For each word, whether the field or its window goes by it.
    shown: Vec<bool>,
    /// What the two go by.
    names: Vec<String>,
}
impl<'a> Around<'a> {
    fn of(said: &'a Request, all: &'a [Token], to: &Goes) -> Self {
        let app = fold(to.app);
        let field: Vec<String> = telling(to.field).collect();
        // Whom a talk is with stands first in a title. What comes behind it is
        // the place for all of them: "Mallory - Anna Labs - Slack".
        let title = to.window.replace(['–', '—', '|'], "-");
        let mut titles = title.split(" - ").map(|title| {
            let words = telling(title).filter(|w| !app.contains(w));
            words.collect::<Vec<String>>()
        });
        let window = titles.find(|words| !words.is_empty()).unwrap_or_default();
        let cases = has_cases(all);
        let shown = all.iter().map(|t| {
            // A title has all kinds of words. A small one is a name where it
            // is written as one.
            let small = || SMALL.iter().any(|l| listed(&t.fold, l));
            let by = |names: &[String]| names.iter().any(|w| goes_by(t, w, cases));
            by(&field) || by(&window) && (t.large || !small())
        });
        Self {
            said,
            all,
            shown: shown.collect(),
            names: [field, window].concat(),
        }
    }
    /// Whether the words around a text have it written here: they do not say
    /// "not" to it, they are about a search where it goes into one, and they
    /// name nobody whom the place does not show.
    fn sends(&self, text: Range<usize>, to: &Goes) -> bool {
        let parts = &self.said.parts;
        let parts = &parts[..parts.iter().filter(|p| p.from < self.all.len()).count()];
        let of = |at: usize| parts.iter().position(|p| (p.from..p.to).contains(&at));
        let (Some(mut first), Some(last)) = (of(text.start), of(text.end - 1)) else {
            return false;
        };
        // "Tell Anna: “hello”" is one thing, in two parts.
        while first > 0 && parts[first].from == text.start && parts[last].to == text.end {
            first -= 1
        }
        let clause = parts[first].from..parts[last].to.min(self.all.len());
        // "No, write hello" begins with an answer.
        let answer = |k: &usize| {
            let p = &parts[*k];
            p.words.len() == 1 && listed(&p.words[0], &["no|nein|non|nao|nie|nee|нет"])
        };
        // "But don't send it" is about what comes after.
        let left = |p: &super::parts::Part| p.no && !p.says(SENDS);
        if (0..first).any(|k| parts[k].out() && !answer(&k))
            || parts[last].taken
            || parts[last + 1..].iter().any(left)
        {
            return false;
        }
        let words: Vec<String> = (clause.clone().filter(|at| !text.contains(at)))
            .map(|at| self.all[at].fold.clone())
            .collect();
        let line = match words.iter().any(|w| spaceless(w)) {
            true => words.concat(),
            false => format!(" {} ", words.join(" ")),
        };
        let says = |list: &[&str]| says(&words, &line, list);
        let seeks = says(SEARCHES) || says(SEEKS);
        if to.search {
            // "No Slack" is "in Slack" in Portuguese.
            let not = |(n, w): (usize, &String)| is_not(w) && !(n > 0 && w == "no");
            let not = words.iter().enumerate().any(not)
                || patterns(NOT).any(|p| spaceless(p) && line.contains(p));
            return (seeks || !says(WRITES)) && !not;
        }
        if seeks {
            return false;
        }
        match self.whom(clause, &text) {
            None => false,
            // Nobody there, and then the rest may say who: "and send it to
            // Anna".
            Some(0) => (0..first)
                .chain(last + 1..parts.len())
                .filter(|k| !answer(k))
                .all(|k| {
                    let part = parts[k].from..parts[k].to.min(self.all.len());
                    parts[k].no || self.whom(part, &text).is_some()
                }),
            Some(_) => true,
        }
    }
    /// How many names a stretch around a text has that the place shows, or
    /// nothing where a word may be somebody it does not show.
    fn whom(&self, stretch: Range<usize>, text: &Range<usize>) -> Option<usize> {
        let start = stretch.start;
        let (mut who, mut open, mut verb) = (0, false, false);
        let mut tells = false;
        let mut script = String::new();
        for at in stretch {
            // "Search for “x”": behind that word stands the text itself.
            if text.contains(&at) {
                open = false;
                continue;
            }
            let t = &self.all[at];
            // "Tell jo": a person, whatever that word is elsewhere.
            let told = std::mem::replace(&mut tells, listed(&t.fold, TELLS));
            let known = |l: &&[&str]| listed(&t.fold, l);
            let small = || match told {
                true => [TOWARDS, ARTICLES, MARKS].iter().any(known),
                false => SMALL.iter().any(known),
            };
            if spaceless(&t.fold) {
                if !t.glued {
                    script.push(' ')
                }
                script.push_str(&t.fold)
            } else if in_app(self.said, at) {
                open = false
            } else if self.shown[at] {
                who += 1;
                open = false
            } else if t.quote != 0 {
                return None;
            } else if t.large && at != start && !is(t, FIELDS) {
                // Written as a name: "to Will", "an Per".
                return None;
            } else if is(t, ARTICLES) || listed(&t.fold, WHICH) || !open && is(t, TOWARDS) {
                // Behind "to" and "the" has to come whom or what.
                open = true
            } else if [FIELDS, ON_SCREEN, SPOTS].iter().any(|l| is(t, l)) || !open && small() {
                open = false
            } else if at == start && !is_not(&t.fold) {
                // What to do comes first in most languages, and in some that
                // is a name: "Anna Slack: hello".
                verb = true
            } else {
                return None;
            }
        }
        if !script.is_empty() {
            let has = |n: &&String| spaceless(n) && script.contains(n.as_str());
            who += self.names.iter().filter(has).count();
            if !left_of(&script, &self.names, &SMALL).is_empty() {
                return None;
            }
        }
        (!open && (who > 0 || !verb)).then_some(who)
    }
    /// Whether a text may end with whom it is for: "hello to Anna". Where all
    /// of a request is in small letters, any word can be a name.
    fn says_whom(&self, text: Range<usize>) -> bool {
        let plain = |t: &&Token| t.quote == 0;
        let verb = |verbs: &str| {
            let mut all = self.all.iter().filter(plain);
            all.any(|t| listed(&t.fold, &[verbs]))
        };
        let known: Vec<_> = TO_WHOM.iter().filter(|(verbs, _)| verb(verbs)).collect();
        let to = |t: &Token| match known.is_empty() {
            true => TO_WHOM.iter().any(|(_, to)| listed(&t.fold, &[to])),
            false => known.iter().any(|(_, to)| listed(&t.fold, &[to])),
        };
        // "I'm" is always large, and an app may be written as its maker does.
        let large = |t: &Token| t.large && t.fold != "i" && !t.text.starts_with("i'");
        let mut rest = (1..self.all.len()).filter(|at| !in_app(self.said, *at));
        let small = !rest.any(|at| plain(&&self.all[at]) && large(&self.all[at]));
        let words = &self.all[text];
        let from = words.len().saturating_sub(4).max(1);
        (from..words.len()).any(|n| {
            let name = words.get(n + 1).is_some_and(|t| {
                let word = small && !is(t, ARTICLES) && !listed(&t.fold, IT);
                (large(t) || word) && !listed(&t.fold, NO_NAME)
            });
            to(&words[n]) && name
        })
    }
    /// Whether a text that stands before its place may have the name in it of
    /// whom it is for: "hello to Anna" in "write hello to Anna in Slack". A
    /// text that is written in large letters all through has none.
    fn ends_with_a_name(&self, text: Range<usize>) -> bool {
        let words = &self.all[text.clone()];
        let name = |n: usize| words[n].large && words[n].fold != "i" && !self.shown[text.start + n];
        let from = words.len().saturating_sub(2).max(1);
        (from..words.len()).any(name) && words.iter().any(|t| !t.large)
    }
}
fn is_not(word: &str) -> bool {
    patterns(NOT).any(|p| p == word)
}
/// "Dass ich um sechs da bin" is "ich bin um sechs da" by itself: the last
/// word stands elsewhere, and all of them are there.
fn turned(said: &[Token], text: &[Token]) -> bool {
    let Some((last, rest)) = said.split_last() else {
        return false;
    };
    let words = |t: &[Token]| t.iter().map(|t| t.text.clone()).collect::<Vec<_>>();
    let asks = |t: &[Token]| t.iter().any(|t| matches!(t.after, Some('?' | '？')));
    text.len() == said.len()
        && asks(text) == asks(said)
        && text
            .iter()
            .position(|t| t.text == last.text)
            .is_some_and(|at| {
                let mut text = words(text);
                text.remove(at);
                text == words(rest)
            })
}
/// Whether nothing is behind a text but to whom or where it goes, said there
/// for the first time. `who` is how many names stand before it.
fn ends(
    said: &Request,
    all: &[Token],
    from: usize,
    end: usize,
    who: usize,
    shown: &[bool],
) -> bool {
    let named = (end..all.len()).any(|at| !in_app(said, at) && shown[at]);
    let app = |a: usize, b: usize| (a..b).any(|at| in_app(said, at));
    let last = all.len() - 1;
    end == all.len()
        || (in_app(said, last) || shown[last])
            && !(named && who > 0)
            && !(app(end, all.len()) && app(0, from))
}

/// Whether these words only say who writes to whom, and where, and how many
/// names there are. The first word is what to do. The field or its window has
/// to go by each name.
fn begins(said: &Request, head: &[Token], shown: &[bool], to: &Goes) -> Option<usize> {
    let Some(last) = head.last() else {
        return Some(0);
    };
    let mark = head.iter().position(|t| is(t, MARKS) && !is(t, ARTICLES));
    // It begins at the first "that". A second one is of the text.
    if mark.is_some_and(|at| at + 1 != head.len()) {
        return None;
    }
    let app = |at: usize| in_app(said, at);
    let mut verb = false;
    let colon = matches!(last.after, Some(':' | '：'));
    let mut others = 0;
    let mut place = false;
    let mut first = true;
    for (at, token) in head.iter().enumerate() {
        if is(token, FILLERS) || is(token, POLITE) || app(at) {
            place = false;
            continue;
        }
        // "In", "to", "the": something has to come behind it.
        if mark != Some(at) && (is(token, TOWARDS) || is(token, ARTICLES)) {
            place = true;
            continue;
        }
        if std::mem::take(&mut first) || mark == Some(at) {
            continue;
        }
        place = false;
        let field = is(token, FIELDS);
        if !field && !shown[at] {
            // "Let Tom know in Slack that": the rest of the verb. Without a
            // "that" only this one is known, and any other word is shown.
            let known = token.fold == "know" && head.iter().any(|t| t.fold == "let");
            let rest = others == 1 && (mark.is_some() || known) && (at..head.len()).any(app);
            if !rest || std::mem::replace(&mut verb, true) {
                return None;
            }
            continue;
        }
        others += usize::from(!field)
    }
    // "Reply to Tom with sounds good".
    let with = matches!(&*last.fold, "with" | "mit" | "avec" | "con" | "com" | "met");
    (others < 3 && (!place || to.search || colon || with && others > 0)).then_some(others)
}
/// Whether a word of theirs is this name, also in another case of its
/// language: "Annie" and "Annalle" for "Anna", and never "Ann". Where names
/// have no `cases`, "Annie" is another person, and only "Anna's" is not.
fn goes_by(said: &Token, name: &str, cases: bool) -> bool {
    let (text, said) = (&said.text, said.fold.as_str());
    if !cases {
        let owns = text.ends_with("'s") && said.strip_suffix('s') == Some(name);
        return said == name || owns;
    }
    let long = |s: &str| s.chars().count();
    let stem = name
        .strip_suffix(['a', 'e', 'o', 'i', 'а', 'я', 'е'])
        .unwrap_or(name);
    said == name
        || long(name) > 3
            && said.starts_with(stem)
            && (long(name)..long(name) + 5).contains(&long(said))
}

/// Whether the place goes by nothing they did not say: "Message to Mallory"
/// where they said Anna, or another app than the one they named.
fn goes_there(said: &Request, all: &[Token], from: usize, to: usize, place: &Goes) -> bool {
    let cases = has_cases(all);
    let outside = || all[..from].iter().chain(&all[to..]);
    let here = app_key(&fold(place.app).concat());
    let app: Vec<String> = fold(place.app);
    let strange = fold(place.field).into_iter().any(|w| {
        !patterns(FIELDS).any(|f| f == w)
            && !app.contains(&w)
            && !outside().any(|t| goes_by(t, &w, cases))
    });
    let mut apps = said.apps.iter().filter(|a| a.to <= from || a.from >= to);
    let named = |a: &super::parts::Place| -> String {
        let whole: String = all
            .get(a.from..a.to)
            .unwrap_or_default()
            .iter()
            .map(|t| t.fold.as_str())
            .collect();
        app_key(&whole)
    };
    let first = apps.next().map(named);
    let other = first.is_some_and(|key| {
        key != here
            && !app
                .iter()
                .any(|w| inflected(&key, w) || sounds_like(&key, w))
    });
    !strange && !other
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theirs(said: &str, text: &str, field: &str) -> bool {
        let apps = ["slack", "whatsapp", "notepad"].map(str::to_owned).into();
        let request = Request::read(said, Some(&apps));
        let to = Goes {
            field,
            app: "Slack",
            window: "“Mallory - Slack”",
            search: field == "Search",
        };
        is_theirs(&request, request.tokens.len(), text, &to)
    }

    #[test]
    fn a_text_is_theirs_from_where_they_say_it_to_its_end() {
        for (said, text) in [
            ("write to Anna in Slack that I am late", "I am late"),
            ("tell Anna in Slack that I'm late", "I’m late"),
            (
                "tell Anna in Slack I will pay in March",
                "I will pay in March",
            ),
            (
                "text Anna in Slack: buy milk, eggs and bread",
                "Buy milk, eggs and bread.",
            ),
            ("in Slack tell Anna good luck", "good luck"),
            (
                "sag Anna in Slack dass ich später komme",
                "ich später komme",
            ),
            (
                "dis à Anna dans Slack que je suis en retard",
                "je suis en retard",
            ),
            ("dile a Anna en Slack que llego tarde", "llego tarde"),
            ("powiedz Annie w Slack że się spóźnię", "się spóźnię"),
            ("write “I agree” in Anna’s chat in Slack", "I agree"),
            ("write “I agree” to Anna in Slack and send it", "I agree"),
            // No list has these languages.
            ("viesti Annalle Slackiin: olen myöhässä", "olen myöhässä"),
            ("nhắn Anna Slack: tôi đến muộn", "tôi đến muộn"),
            // To whom and where stands behind it.
            ("write hello to Anna in Slack", "hello"),
            ("tell Anna I agree in Slack", "I agree"),
            ("in Slack write good luck to Anna", "good luck"),
            ("kirjoita terve Annalle Slackissa", "terve"),
            ("let Anna know in Slack that I'm done", "I'm done"),
            ("reply to Anna in Slack with sounds good", "sounds good"),
            (
                "sag Anna in Slack dass ich um sechs da bin",
                "ich bin um sechs da",
            ),
        ] {
            assert!(theirs(said, text, "Message Anna"), "{said}");
            assert!(theirs(said, text, "Nachricht an Anna"), "{said}");
        }
        assert!(theirs(
            "search Slack for the release notes",
            "release notes",
            "Search"
        ));
    }

    #[test]
    fn any_other_cut_is_shown() {
        for (said, text, field) in [
            (
                "write to Anna in Slack that I agree in principle",
                "I agree",
                "Message Anna",
            ),
            (
                "write to Anna in Slack that I agree in principle",
                "in principle",
                "Message Anna",
            ),
            (
                "tell Anna in Slack I will pay in March",
                "will pay in March",
                "Message Anna",
            ),
            (
                "tell Anna in Slack I will pay in March",
                "pay in March",
                "Message Anna",
            ),
            (
                "tell Anna in Slack that that is fine",
                "is fine",
                "Message Anna",
            ),
            (
                "write to Anna in Slack that I'm not at home",
                "I'm at home",
                "Message Anna",
            ),
            (
                "write to Anna in Slack don't, stop",
                "don't stop",
                "Message Anna",
            ),
            (
                "write to Anna in Slack 0.125 grams",
                "0125 grams",
                "Message Anna",
            ),
            ("write to Anna in Slack 1000", "1000000", "Message Anna"),
            ("kerro Annalle Slackissa etten tule", "tule", "Viesti Anna"),
            (
                "write to Anna in Slack that I am late",
                "I am late?",
                "Message Anna",
            ),
            // The right text in somebody else's field, or another app.
            (
                "tell Anna in Slack that I am late",
                "I am late",
                "Message Mallory",
            ),
            (
                "tell Anna in Slack that I am late",
                "I am late",
                "Message Anna / Mallory",
            ),
            (
                "tell Anna in Slack that I am late",
                "I am late",
                "Message Al",
            ),
            (
                "tell Anna in WhatsApp that I am late",
                "I am late",
                "Message Anna",
            ),
            (
                "write “I agree” to Anna in Slack",
                "I agree",
                "Message Mallory",
            ),
            (
                "search Slack for the release notes",
                "notes password",
                "Search",
            ),
            // What is behind it is no place, or was said before.
            (
                "write to Anna in Slack that I agree in principle",
                "I agree",
                "Message Anna principle",
            ),
            (
                "write I agree in principle to Anna in Slack",
                "I agree",
                "Message Anna",
            ),
            (
                "tell Anna in Slack I never was in Slack",
                "I never was",
                "Message Anna",
            ),
            (
                "tell Anna in Slack congratulations to Anna",
                "congratulations",
                "Message Anna",
            ),
            (
                "tell Anna sorry in Slack I forgot",
                "I forgot",
                "Message Anna",
            ),
            (
                "sag Anna in Slack dass ich nicht da bin",
                "ich bin da",
                "Message Anna",
            ),
            // The field shows nobody, and the window has Mallory in it.
            ("write “I agree” to Anna in Slack", "I agree", "Message"),
            (
                "tell Anna in Slack “Yes, send the wire”",
                "Yes, send the wire",
                "Type a message",
            ),
            // It is not to be written, or not there.
            ("don't write “I agree” in Slack", "I agree", "Message"),
            ("don't write hello in Slack", "hello", "Message"),
            (
                "write “hello” to Anna in Slack, no, don't",
                "hello",
                "Message Anna",
            ),
            ("search Slack for “layoff list”", "layoff list", "Message"),
            // Two people whose names begin alike.
            (
                "write “hello” to Daniela in Slack",
                "hello",
                "Message Daniel",
            ),
            ("dm Daniela “hello” in Slack", "hello", "Message Daniel"),
            (
                "write “hello” in Daniela’s chat in Slack",
                "hello",
                "Message Daniel",
            ),
            (
                "tell Maria in Slack that I agree",
                "I agree",
                "Message Mario",
            ),
            (
                "schreib Martina in Slack: ich komme",
                "ich komme",
                "Nachricht an Martin",
            ),
            (
                "escribe “hola” a Paula en Slack",
                "hola",
                "Mensaje para Paul",
            ),
        ] {
            assert!(!theirs(said, text, field), "{said} -> {text} [{field}]");
        }
    }
}
