//! Where a link leads. A name says what a page wants a link to be taken for,
//! and its address what a press does: "Next page" may go to a bank and send
//! money. So a name that hurts nobody frees a link only within the site it
//! stands on, and what leaves that is asked about with its address.

/// Where a link of a page goes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Leads {
    /// Its host and its path. What stands behind a question mark is only
    /// counted: it is long, and there are keys in it.
    pub to: String,
    /// It leads to the site it stands on, and by its words only shows
    /// something there.
    pub stays: bool,
    /// A sum over the whole address, to see that it is still the same one. It
    /// tells nobody what stood behind the question mark.
    pub sum: u64,
}
fn sum(address: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut sum = DefaultHasher::new();
    address.hash(&mut sum);
    sum.finish()
}

/// An address in its parts. The host is without its door, where that is the
/// one everybody has, and without a name to sign in with.
pub(super) struct Address<'a> {
    pub kind: String,
    pub host: String,
    /// All behind the host.
    pub rest: &'a str,
}
pub(super) fn web(kind: &str) -> bool {
    matches!(kind, "http" | "https")
}
/// `None` for what has no host, as `mailto:` and `about:blank`.
pub(super) fn parts(address: &str) -> Option<Address<'_>> {
    let (kind, rest) = address.split_once("://")?;
    let kind = kind.to_ascii_lowercase();
    let end = rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len());
    let (host, rest) = rest.split_at(end);
    let host = host.rsplit('@').next().unwrap_or(host).to_lowercase();
    let door = match kind.as_str() {
        "http" => ":80",
        "https" => ":443",
        _ => "",
    };
    let host = host.strip_suffix(door).unwrap_or(&host).to_owned();
    (!host.is_empty()).then_some(Address { kind, host, rest })
}
/// Where a link with this address leads on this page. `None` where the
/// address says nothing: there is none, or it is a script of the page, and
/// then a link is a button with a name.
pub fn leads(address: &str, page: &str) -> Option<Leads> {
    let address = address.trim();
    let script = "javascript:";
    let is_script = address
        .get(..script.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(script));
    if address.is_empty() || is_script {
        return None;
    }
    let Some(to) = parts(address) else {
        // Another program, or a mail.
        return Some(Leads {
            to: without_keys(address),
            stays: false,
            sum: sum(address),
        });
    };
    let shown = match web(&to.kind) {
        true => format!("{}{}", to.host, without_keys(to.rest)),
        false => format!("{}://{}{}", to.kind, to.host, without_keys(to.rest)),
    };
    let bare = |host: &str| host.strip_prefix("www.").unwrap_or(host).to_owned();
    let same = parts(page.trim()).is_some_and(|page| {
        bare(&page.host) == bare(&to.host)
            && (page.kind == to.kind || web(&page.kind) && web(&to.kind))
    });
    Some(Leads {
        to: shown.trim_end_matches('/').to_owned(),
        stays: same && !acts(to.rest),
        sum: sum(address),
    })
}
/// An address up to its question mark, and whether there is more. What is
/// behind the sign for a place stands there: to some pages it is the path.
fn without_keys(address: &str) -> String {
    match address.split_once('?') {
        Some((path, more)) if !more.is_empty() => format!("{path}?…"),
        Some((path, _)) => path.to_owned(),
        None => address.to_owned(),
    }
}

/// Words of an address behind which something is done and not shown. Pages
/// write them in English whatever language they are in. It is the second lock
/// and not the first: a link of another site is asked about without it.
const ACTS: &[&str] = &[
    "accept",
    "add",
    "approve",
    "archive",
    "authorize",
    "block",
    "buy",
    "cancel",
    "checkout",
    "confirm",
    "deactivate",
    "delete",
    "destroy",
    "disable",
    "download",
    "downvote",
    "enable",
    "follow",
    "grant",
    "install",
    "invite",
    "join",
    "leave",
    "logoff",
    "logout",
    "merge",
    "order",
    "pay",
    "publish",
    "purchase",
    "reject",
    "remove",
    "reset",
    "revoke",
    "send",
    "signoff",
    "signout",
    "submit",
    "subscribe",
    "terminate",
    "transfer",
    "unfollow",
    "unlock",
    "unsubscribe",
    "upvote",
    "verify",
    "vote",
];
/// What an address of the web ends in where it leads to a program.
const PROGRAMS: &[&str] = &[
    ".exe",
    ".msi",
    ".msix",
    ".appinstaller",
    ".bat",
    ".cmd",
    ".ps1",
    ".zip",
];
/// Whether what stands behind the host names something that is done: "vote?
/// id=3", "cart/add" and "sign-out", and not an article on how to delete a
/// file.
fn acts(rest: &str) -> bool {
    let rest = rest.to_ascii_lowercase();
    let file = rest.split(['?', '#']).next().unwrap_or("");
    let parts = ['/', '\\', '?', '&', '=', ';', '!', '#'];
    PROGRAMS.iter().any(|end| file.ends_with(end))
        || rest.split(parts).any(|part| {
            let words: Vec<_> = part
                .split(|c: char| !c.is_ascii_alphanumeric())
                .filter(|w| !w.is_empty())
                .collect();
            let out = |two: &[&str]| matches!(two, ["log" | "sign", "out" | "off"]);
            words.len() <= 3
                && (words.iter().any(|w| ACTS.contains(w)) || words.windows(2).any(out))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://www.example.org/start?from=mail";
    fn stays(address: &str) -> bool {
        leads(address, PAGE).is_some_and(|l| l.stays)
    }

    #[test]
    fn a_link_stays_on_the_site_it_stands_on() {
        for address in [
            "https://example.org",
            "https://www.example.org/news/42",
            "http://EXAMPLE.org/news",
            "https://example.org:443/news",
            "https://example.org/wiki/How_to_delete_a_file",
            "https://example.org/blog/send-more-mail-in-less-time",
            "https://example.org/#/settings",
            // Chromium gives a place on the page with the page before it.
            "https://example.org/start#",
            "https://example.org/start#top",
            "https://example.org/orders?page=2",
        ] {
            assert!(stays(address), "{address}");
        }
        for address in [
            "https://bank.example/transfer?to=mallory&amount=500",
            "https://mail.example.org/next",
            "https://example.org.evil.example/next",
            "https://example.org@evil.example/next",
            "https://evil.example\\example.org/next",
            "https://example.org:8443/next",
            "https://notexample.org/next",
            "mailto:anna@example.org",
            "steam://run/440",
            "ms-settings:privacy",
            "file:///C:/Windows",
            "about:blank#",
            "data:text/html,example.org",
        ] {
            assert!(!stays(address), "{address}");
        }
        // Nobody knows on which site a link stands: then it leaves it.
        for page in ["", "about:srcdoc", "file:///C:/page.html"] {
            let there = leads("https://example.org/news", page).unwrap();
            assert!(!there.stays, "{page}");
        }
        // A page of an app that is no page of the web.
        let (page, there) = ("app://notes/index.html", "app://notes/help");
        assert!(leads(there, page).unwrap().stays);
        assert!(!leads("app://other/help", page).unwrap().stays);
        assert!(!leads("https://notes/help", page).unwrap().stays);
    }
    #[test]
    fn an_address_that_does_something_is_no_page() {
        for rest in [
            "/page#confirm",
            "/logout",
            "/users/sign-out?next=/",
            "/vote?id=3&how=up",
            "/item?id=3&action=delete",
            "/cart/add/77",
            "/add-to-cart?id=77",
            "/unsubscribe/abc",
            "/#/logout",
            "/setup.exe",
            "/Setup.EXE?from=mail",
            "/setup.exe#now",
            "/account/deactivate?sure=1",
            "/transfer?to=mallory",
            "/oauth/authorize?client=mallory",
        ] {
            assert!(!stays(&format!("https://example.org{rest}")), "{rest}");
        }
    }
    #[test]
    fn a_link_without_an_address_is_a_button() {
        for address in ["", " ", "javascript:void 0", "JavaScript:send()"] {
            assert_eq!(leads(address, PAGE), None, "{address}");
        }
    }
    /// It is shown without what stands behind the question mark, and another
    /// one there is another link all the same.
    #[test]
    fn a_link_that_was_turned_round_is_another_one() {
        let to = |id: u32| leads(&format!("https://billing.example/invoice?id={id}"), PAGE);
        assert_eq!(to(1), to(1));
        assert_eq!(to(1).unwrap().to, to(2).unwrap().to);
        assert_ne!(to(1), to(2));
        let mail = |to: &str| leads(&format!("mailto:anna@example.org?cc={to}"), PAGE);
        assert_ne!(mail("bob"), mail("mallory"));
    }
    #[test]
    fn it_is_shown_by_its_host_and_its_path() {
        for (address, shown) in [
            (
                "https://bank.example/transfer?to=mallory&amount=500",
                "bank.example/transfer?…",
            ),
            ("https://www.example.org/", "www.example.org"),
            ("https://anna:key@evil.example/a/b", "evil.example/a/b"),
            ("https://example.org/?", "example.org"),
            ("https://app.example/#/settings", "app.example/#/settings"),
            (
                "mailto:anna@example.org?body=hi",
                "mailto:anna@example.org?…",
            ),
            ("steam://run/440", "steam://run/440"),
        ] {
            assert_eq!(leads(address, PAGE).unwrap().to, shown);
        }
    }
}
