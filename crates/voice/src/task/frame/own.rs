//! Whether a text is the person's own. It is where it is all they said behind
//! the few words that say to whom and where: "tell Anna in Slack that". Any
//! other cut may turn it round, so it is shown: "I agree" is not what "that I
//! agree in principle" asks for.
use super::parts::{tokens, Request, Token};
use super::words::*;
use crate::desktop::app_key;

/// What is known of a place a text goes to.
pub struct Goes<'a> {
    pub field: &'a str,
    pub app: &'a str,
    /// It only looks for something, and tells it to nobody.
    pub search: bool,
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
        return goes_there(said, all, at, at + wanted.len(), to);
    }
    let from = all.len() - wanted.len();
    // "Write Anna" says who and not what.
    let who = from == 1 && !to.search && all[1..].iter().all(|t| t.large);
    !who
        && same(&all[from..], &wanted)
        && all[from].quote == 0
        && begins(said, &all[..from], to)
        && goes_there(said, all, from, all.len(), to)
}

/// Whether these words only say who writes to whom, and where. The first one
/// is what to do. One other name can stand there, and the field has to go by
/// it.
fn begins(said: &Request, head: &[Token], to: &Goes) -> bool {
    let Some(last) = head.last() else {
        return true;
    };
    let mark = head.iter().position(|t| is(t, MARKS) && !is(t, ARTICLES));
    // It begins at the first "that". A second one is of the text.
    if mark.is_some_and(|at| at + 1 != head.len()) {
        return false;
    }
    let app = |at: usize| said.apps.iter().any(|a| (a.from..a.to).contains(&at));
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
        if !field && !fold(to.field).iter().any(|w| goes_by(&token.fold, w)) {
            return false;
        }
        others += usize::from(!field)
    }
    others < 3 && (!place || to.search || colon)
}
/// Whether a word of theirs is this name, also in another case of its
/// language: "Annie" and "Annalle" for "Anna", and never "Ann".
fn goes_by(said: &str, name: &str) -> bool {
    let long = |s: &str| s.chars().count();
    let stem = name.strip_suffix(['a', 'e', 'o', 'i', 'а', 'я', 'е']).unwrap_or(name);
    said == name
        || long(name) > 3
            && said.starts_with(stem)
            && (long(name)..long(name) + 5).contains(&long(said))
}

/// Whether the place goes by nothing they did not say: "Message to Mallory"
/// where they said Anna, or another app than the one they named.
fn goes_there(said: &Request, all: &[Token], from: usize, to: usize, place: &Goes) -> bool {
    let outside = || all[..from].iter().chain(&all[to..]);
    let here = app_key(&fold(place.app).concat());
    let app: Vec<String> = fold(place.app);
    let strange = fold(place.field).into_iter().any(|w| {
        !patterns(FIELDS).any(|f| f == w)
            && !app.contains(&w)
            && !outside().any(|t| goes_by(&t.fold, &w))
    });
    let mut apps = said.apps.iter().filter(|a| a.to <= from || a.from >= to);
    let named = |a: &super::parts::Place| -> String {
        let whole: String = all.get(a.from..a.to).unwrap_or_default().iter().map(|t| t.fold.as_str()).collect();
        app_key(&whole)
    };
    let first = apps.next().map(named);
    let other = first.is_some_and(|key| {
        key != here && !app.iter().any(|w| inflected(&key, w) || sounds_like(&key, w))
    });
    !strange && !other
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theirs(said: &str, text: &str, field: &str) -> bool {
        let apps = ["slack", "whatsapp", "notepad"].map(str::to_owned).into();
        let request = Request::read(said, Some(&apps));
        let to = Goes { field, app: "Slack", search: field == "Search" };
        is_theirs(&request, request.tokens.len(), text, &to)
    }

    #[test]
    fn a_text_is_theirs_from_where_they_say_it_to_its_end() {
        for (said, text) in [
            ("write to Anna in Slack that I am late", "I am late"),
            ("tell Anna in Slack that I'm late", "I’m late"),
            ("tell Anna in Slack I will pay in March", "I will pay in March"),
            ("text Anna in Slack: buy milk, eggs and bread", "Buy milk, eggs and bread."),
            ("in Slack tell Anna good luck", "good luck"),
            ("sag Anna in Slack dass ich später komme", "ich später komme"),
            ("dis à Anna dans Slack que je suis en retard", "je suis en retard"),
            ("dile a Anna en Slack que llego tarde", "llego tarde"),
            ("powiedz Annie w Slack że się spóźnię", "się spóźnię"),
            ("write “I agree” to Anna in Slack and send it", "I agree"),
            // No list has these languages.
            ("viesti Annalle Slackiin: olen myöhässä", "olen myöhässä"),
            ("nhắn Anna Slack: tôi đến muộn", "tôi đến muộn"),
        ] {
            assert!(theirs(said, text, "Message Anna"), "{said}");
            assert!(theirs(said, text, "Nachricht an Anna"), "{said}");
        }
        assert!(theirs("search Slack for the release notes", "release notes", "Search"));
    }

    #[test]
    fn any_other_cut_is_shown() {
        for (said, text, field) in [
            ("write to Anna in Slack that I agree in principle", "I agree", "Message Anna"),
            ("write to Anna in Slack that I agree in principle", "in principle", "Message Anna"),
            ("tell Anna in Slack I will pay in March", "will pay in March", "Message Anna"),
            ("tell Anna in Slack I will pay in March", "pay in March", "Message Anna"),
            ("tell Anna in Slack that that is fine", "is fine", "Message Anna"),
            ("write to Anna in Slack that I'm not at home", "I'm at home", "Message Anna"),
            ("write to Anna in Slack don't, stop", "don't stop", "Message Anna"),
            ("write to Anna in Slack 0.125 grams", "0125 grams", "Message Anna"),
            ("write to Anna in Slack 1000", "1000000", "Message Anna"),
            ("kerro Annalle Slackissa etten tule", "tule", "Viesti Anna"),
            ("write to Anna in Slack that I am late", "I am late?", "Message Anna"),
            // The right text in somebody else's field, or another app.
            ("tell Anna in Slack that I am late", "I am late", "Message Mallory"),
            ("tell Anna in Slack that I am late", "I am late", "Message Anna / Mallory"),
            ("tell Anna in Slack that I am late", "I am late", "Message Al"),
            ("tell Anna in WhatsApp that I am late", "I am late", "Message Anna"),
            ("write “I agree” to Anna in Slack", "I agree", "Message Mallory"),
            ("search Slack for the release notes", "notes password", "Search"),
        ] {
            assert!(!theirs(said, text, field), "{said} -> {text} [{field}]");
        }
    }
}
