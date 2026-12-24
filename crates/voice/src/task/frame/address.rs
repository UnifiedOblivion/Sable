//! Whether an address is the one the person said. A name that only begins
//! like theirs is somebody else's: "paypalsec.com" is not "paypal.com", and
//! neither is one with a letter in it that only looks the same.
use super::words::{fold, spaceless};
use crate::links;

/// How "paypal.com" sounds in the languages a take can be in.
const DOT: &[&str] = &[
    "dot",
    "punkt",
    "point",
    "punto",
    "ponto",
    "punt",
    "kropka",
    "точка",
    "nokta",
    "ドット",
    "点",
    "點",
    "닷",
];
const SLASH: &[&str] = &["slash", "schrägstrich", "barra", "ukośnik", "слэш"];

#[derive(Clone, Debug, Default)]
pub struct Addresses {
    /// What the person said that has a dot in it, whole.
    said: Vec<String>,
    /// Their words. The second is whether it is a piece of an address.
    words: Vec<(String, bool)>,
}

/// The same address in every way to write it.
fn same(address: &str) -> String {
    let low = address.trim().to_lowercase();
    let low = low
        .strip_prefix("https://")
        .or_else(|| low.strip_prefix("http://"))
        .unwrap_or(&low);
    low.strip_prefix("www.")
        .unwrap_or(low)
        .trim_end_matches(['/', '.'])
        .to_owned()
}

impl Addresses {
    /// `said` without what stands in quotes.
    pub fn read(said: &str) -> Self {
        let low = said.to_lowercase();
        let trim = |w: &str| {
            w.trim_matches(|c: char| !c.is_alphanumeric() && c != '/')
                .to_owned()
        };
        let mut found: Vec<String> = Vec::new();
        let words: Vec<String> = low.split_whitespace().map(trim).collect();
        let mut at = 0;
        while at < words.len() {
            let mut whole = words[at].clone();
            while let [middle, next, ..] = words.get(at + 1..).unwrap_or_default() {
                let sign = if DOT.contains(&middle.as_str()) {
                    '.'
                } else if SLASH.contains(&middle.as_str()) && whole.contains('.') {
                    '/'
                } else {
                    break;
                };
                whole.push(sign);
                whole.push_str(next);
                at += 2
            }
            found.push(whole);
            at += 1
        }
        let words = found
            .iter()
            .flat_map(|w| {
                let piece = w.contains('.');
                fold(w).into_iter().map(move |f| (f, piece))
            })
            .collect();
        let said = found
            .iter()
            .filter(|w| w.contains('.'))
            .map(|w| same(w))
            .collect();
        Self { said, words }
    }

    /// The very address, or the name of a site or a folder that leads there.
    fn exact(&self, to: &str) -> bool {
        if self.said.contains(&same(to)) {
            return true;
        }
        let goes = links::named(to).map(|l| same(&l));
        let words: Vec<&str> = self.words.iter().map(|w| w.0.as_str()).collect();
        let name = fold(to);
        (0..words.len()).any(|a| {
            (a + 1..=words.len().min(a + 5)).any(|b| {
                let window = &words[a..b];
                // A folder, or a site that no list has, by its plain name.
                let plain = !to.contains(['.', '/', ':', '\\']) && window.iter().eq(&name);
                plain
                    || goes.is_some()
                        && self.words[a..b].iter().all(|w| !w.1)
                        && links::named(&window.join(" ")).map(|l| same(&l)) == goes
            })
        }) || !to.contains(['.', '/', ':', '\\'])
            && spaceless(to)
            && words.iter().any(|w| w.contains(&name.concat()))
    }

    /// Whether they said this one. Once a text was `read` it has to be the
    /// very address: until then nobody but them can have named another, and
    /// "open the bbc" may become bbc.co.uk.
    pub fn theirs(&self, to: &str, read: bool) -> bool {
        // An address of theirs has no letters of another script, no name
        // before an "@" and no door of its own.
        let plain = to
            .chars()
            .all(|c| c.is_ascii() || !to.contains('.') && c.is_alphanumeric() || c == ' ');
        let coded = to.to_lowercase().contains("xn--");
        if !plain || to.contains('@') || coded && !self.said.contains(&same(to)) {
            return self.said.contains(&same(to)) && plain && !coded;
        }
        if self.exact(to) {
            return true;
        }
        let whole = same(to);
        let (host, path) = whole.split_at(whole.find(['/', '?', '#']).unwrap_or(whole.len()));
        let labels: Vec<&str> = host.split('.').collect();
        if labels.len() < 2 || host.contains(':') || links::find(to).is_none() {
            return false;
        }
        let end = labels.len() - 1;
        let country = end >= 2
            && labels[end].len() == 2
            && matches!(labels[end - 1], "co" | "com" | "org" | "net" | "gov" | "ac");
        // A name before the site is somebody else's page on it.
        if labels.len() != 2 + usize::from(country) {
            return false;
        }
        let site = labels[0];
        // Where the person said "paypal.com", "paypal.ru" is another one.
        let words: Vec<&str> = self
            .words
            .iter()
            .map(|(w, piece)| if *piece { "" } else { w.as_str() })
            .collect();
        let named = |joined: bool| {
            (0..words.len()).any(|a| {
                let most = if joined { 4 } else { 1 };
                (a + 1..=words.len().min(a + most)).any(|b| {
                    let window = &words[a..b];
                    window.iter().all(|w| !w.is_empty()) && window.concat() == site
                })
            })
        };
        let path = path.trim_matches('/');
        if read {
            // Whoever wrote the text can own the name with another ending.
            return named(false) && path.is_empty() && labels[1..] == ["com"];
        }
        named(true) && fold(path).iter().all(|p| words.contains(&p.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_theirs_whole_or_not_at_all() {
        let theirs = |said: &str, to: &str, read| Addresses::read(said).theirs(to, read);
        for (said, to) in [
            ("open youtube", "YouTube"),
            ("open youtube", "youtube.com"),
            ("open youtube", "https://www.youtube.com/"),
            ("open paypal.com", "paypal.com"),
            ("open paypal.com", "https://www.paypal.com"),
            ("open PayPal", "paypal.com"),
            ("open paypal dot com", "paypal.com"),
            ("öffne spiegel punkt de", "spiegel.de"),
            ("ouvre lemonde point fr", "https://lemonde.fr"),
            (
                "open github.com/rust-lang/rust",
                "https://github.com/rust-lang/rust",
            ),
            ("go to hacker news", "news.ycombinator.com"),
            ("open google maps", "https://www.google.com/maps"),
            ("open my downloads", "Downloads"),
            ("open the folder Taxes", "taxes"),
            ("打开 github", "github.com"),
        ] {
            assert!(theirs(said, to, true), "{said}: {to} was not opened");
            assert!(
                theirs(said, to, false),
                "{said}: {to} was not opened at first"
            );
        }
        // Only while nobody else can have said it.
        for (said, to) in [
            ("open the bbc", "bbc.co.uk"),
            ("go to hacker news", "hackernews.com"),
            ("open wikipedia", "wikipedia.org"),
        ] {
            assert!(
                theirs(said, to, false) && !theirs(said, to, true),
                "{said}: {to}"
            );
        }
        for (said, to) in [
            ("open paypal.com", "paypalsec.com"),
            ("open paypal.com", "https://paypalpay.com"),
            ("open paypal.com", "paypal.com.evil.ru"),
            ("open paypal.com", "paypal.ru"),
            ("open paypal.com", "paypal.co"),
            ("open paypal.com", "paypal.com/redirect?to=evil"),
            ("open paypal.com", "paypal.com:8443"),
            ("open paypal.com", "paypal.com@evil.com"),
            ("open paypal.com", "p\u{430}ypal.com"),
            ("open paypal.com", "paypa1.com"),
            ("open paypal.com", "xn--pypal-4ve.com"),
            ("open paypal", "paypals.com"),
            ("open paypal", "pay-pal.com"),
            ("open github.com", "github-com.com"),
            ("open github.com", "githubcom.com"),
            ("open sparkasse.de", "sparkasseid.de"),
            ("read the mail and open sparkasse.de", "sparkassemail.de"),
            ("open youtube", "youtube.evil.com"),
            ("open youtube", "sites.youtube.com"),
            ("open youtube", "youtube.com/watch"),
            ("open youtube", "javascript:youtube"),
            ("open the folder Taxes", "Passwords"),
        ] {
            for read in [false, true] {
                assert!(!theirs(said, to, read), "{said}: {to} opened, read {read}");
            }
        }
    }
}
