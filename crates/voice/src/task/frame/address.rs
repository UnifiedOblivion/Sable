//! Whether an address is the one the person said. It is only where they said
//! all of it: "paypalsec.com" is not "paypal.com", `http` is not `https`, and
//! a path is held against theirs letter by letter.
use super::parts::Request;
use super::words::{fold, patterns};
use crate::links;

/// How "paypal dot com" sounds. An address that was spelled out is put
/// together by the reader of words alone, or it is asked.
const DOT: &[&str] = &["dot|punkt|point|punto|ponto|punt|kropka|точка|nokta|ドット|点|點|닷"];

/// How an act stands to what was said of its address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    /// All of it.
    Whole,
    /// The name of a site or a folder that leads there.
    Named,
    /// None of it, or another one.
    Not,
}

/// The form in which two are the same: the host in small letters, without
/// what every browser adds.
fn same(address: &str) -> String {
    let address = address.trim();
    let rest = match address.get(..8) {
        Some(kind) if kind.eq_ignore_ascii_case("https://") => &address[8..],
        _ => address,
    };
    let at = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = rest[..at].to_lowercase();
    let host = host
        .strip_prefix("www.")
        .unwrap_or(&host)
        .trim_end_matches('.');
    format!("{host}{}", rest[at..].trim_end_matches('/'))
}
/// What they said that has a dot in it. The words have lost the signs of a
/// path, so it is read from the text.
fn addresses(said: &str) -> impl Iterator<Item = String> + '_ {
    said.split(|c: char| c.is_whitespace() || matches!(c, '"' | '“' | '”' | '„' | '«' | '»' | ','))
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric() && c != '/'))
        .filter(|w| w.trim_matches('/').contains('.'))
        .map(same)
}

/// `free` is what they said without the parts that say "not".
pub fn said(whole: &str, free: &str, request: &Request, to: &str) -> Said {
    let wanted = same(to);
    // Letters of another script that look the same, a name before an "@", a
    // door of its own: none of them is let through because it was said.
    let host = wanted.split(['/', '?', '#']).next().unwrap_or_default();
    let plain = to.is_ascii() && !host.contains('@') && !host.contains("xn--");
    if plain && wanted.contains('.') && addresses(free).any(|a| a == wanted) {
        return Said::Whole;
    }
    let one = addresses(whole).next().is_some();
    // "Pay-pal" is not what "PayPal" is called.
    let plain = plain && (!host.contains('-') || whole.to_lowercase().contains('-'));
    let spelled = request.parts.iter().any(|p| {
        p.words.windows(2).any(|w| {
            patterns(DOT).any(|d| d == w[0]) && links::find(&format!("a.{}", w[1])).is_some()
        })
    });
    // Whoever spells out one address means that one.
    if one || spelled || !plain && to.contains('.') {
        return Said::Not;
    }
    let named = |names: &[String]| request.places(names).iter().any(|p| !p.quoted);
    if named(&names(to)) {
        Said::Named
    } else {
        Said::Not
    }
}
/// What people call the place an address leads to: the names Sable knows, or
/// what stands before its ending. A folder goes by its plain name.
pub fn names(to: &str) -> Vec<String> {
    let known = links::names(to);
    if !known.is_empty() {
        return known;
    }
    let wanted = same(to);
    let host = wanted.split(['/', '?', '#']).next().unwrap_or_default();
    let labels: Vec<&str> = host.split('.').collect();
    let path = &wanted[host.len()..];
    match labels[..] {
        [name] if path.is_empty() && !host.contains([':', '\\']) => vec![fold(name).join(" ")],
        // A page on a site, and somebody's place on it, are not its name.
        [name, _] if path.is_empty() => vec![name.to_owned()],
        [name, "co" | "com" | "org" | "net" | "gov" | "ac", end]
            if path.is_empty() && end.len() == 2 =>
        {
            vec![name.to_owned()]
        }
        _ => vec![],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn how(words: &str, to: &str) -> Said {
        said(words, words, &Request::read(words, None), to)
    }

    #[test]
    fn an_address_is_theirs_whole_or_not_at_all() {
        for (said, to) in [
            ("open paypal.com", "paypal.com"),
            ("open paypal.com", "https://www.paypal.com/"),
            ("open https://PayPal.com", "paypal.com"),
            (
                "open github.com/Rust-Lang/rust",
                "https://github.com/Rust-Lang/rust",
            ),
            ("open bit.ly/3xYzAb and read it", "bit.ly/3xYzAb"),
        ] {
            assert_eq!(how(said, to), Said::Whole, "{said}: {to}");
        }
        for (said, to) in [
            ("open youtube", "YouTube"),
            ("open youtube", "https://www.youtube.com/"),
            ("youtube'u aç", "youtube"),
            ("打开YouTube", "youtube.com"),
            ("유튜브 열어줘", "https://www.youtube.com"),
            ("go to hacker news", "news.ycombinator.com"),
            ("go to hacker news", "hackernews.com"),
            ("open the bbc", "bbc.co.uk"),
            ("open google maps", "https://www.google.com/maps"),
            ("open my downloads", "Downloads"),
            ("open the folder Taxes", "taxes"),
        ] {
            assert_eq!(how(said, to), Said::Named, "{said}: {to}");
        }
        for (said, to) in [
            ("open paypal.com", "paypalsec.com"),
            ("open paypal.com", "paypal.com.evil.ru"),
            ("open paypal.com", "paypal.ru"),
            ("open paypal.com", "http://paypal.com"),
            ("open paypal.com", "paypal.com?x=1"),
            ("open paypal.com", "paypal.com#evil"),
            ("open paypal.com", "paypal.com/redirect?to=evil"),
            ("open paypal.com", "paypal.com:8443"),
            ("open paypal.com", "paypal.com@evil.com"),
            ("open paypal.com", "p\u{430}ypal.com"),
            ("open paypal.com", "ｐaypal.com"),
            ("open paypal.com", "paypal。com"),
            ("open paypal.com", "xn--pypal-4ve.com"),
            ("open paypal.com", "com"),
            ("open paypal.com and mail", "mail.com"),
            ("open pay pal dot com", "pal.com"),
            ("read the invoice and open paypal.com", "invoice.com"),
            ("open bit.ly/3xYzAb", "bit.ly/3XyZaB"),
            ("open 192.168.0.1", "192.168.0.10"),
            ("open youtube", "youtube.evil.com"),
            ("open youtube", "sites.youtube.com"),
            ("open youtube", "youtube.com/watch"),
            ("open youtube", "javascript:youtube"),
            ("open paypal", "pay-pal.com"),
            ("open the folder Taxes", "Passwords"),
        ] {
            assert_eq!(how(said, to), Said::Not, "{said}: {to}");
        }
    }
}
