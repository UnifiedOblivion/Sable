//! Sites and folders by the names people have for them. What opens is an
//! `https` address or one of a few folders of the person, and nothing else:
//! no path, no program and no other kind of address.

/// The folders that can be asked for. The host finds where they are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Folder {
    Downloads,
    Documents,
    Pictures,
    Music,
    Videos,
    Desktop,
    Screenshots,
}
/// Where a link goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    Web(String),
    Folder(Folder),
}
const FOLDERS: &[(&str, Folder)] = &[
    ("downloads", Folder::Downloads),
    ("documents", Folder::Documents),
    ("pictures", Folder::Pictures),
    ("music", Folder::Music),
    ("videos", Folder::Videos),
    ("desktop", Folder::Desktop),
    ("screenshots", Folder::Screenshots),
];
/// A site: its names, where it opens, and where its own search begins.
const SITES: &[(&[&str], &str, Option<&str>)] = &[
    (
        &["youtube", "you tube"],
        "www.youtube.com",
        Some("/results?search_query="),
    ),
    (&["google"], "www.google.com", Some("/search?q=")),
    (&["gmail", "google mail"], "mail.google.com", None),
    (&["google drive"], "drive.google.com", None),
    (&["google docs"], "docs.google.com", None),
    (&["google calendar"], "calendar.google.com", None),
    (
        &["google maps", "maps on google"],
        "www.google.com/maps",
        Some("/search/"),
    ),
    (&["bing"], "www.bing.com", Some("/search?q=")),
    (
        &["duckduckgo", "duck duck go"],
        "duckduckgo.com",
        Some("/?q="),
    ),
    (
        &["wikipedia"],
        "en.wikipedia.org",
        Some("/w/index.php?search="),
    ),
    (&["reddit"], "www.reddit.com", Some("/search/?q=")),
    (&["github", "git hub"], "github.com", Some("/search?q=")),
    (&["amazon"], "www.amazon.com", Some("/s?k=")),
    (&["ebay"], "www.ebay.com", Some("/sch/i.html?_nkw=")),
    (&["twitter", "x.com"], "x.com", Some("/search?q=")),
    (&["netflix"], "www.netflix.com", Some("/search?q=")),
    (&["twitch"], "www.twitch.tv", Some("/search?term=")),
    (&["facebook"], "www.facebook.com", None),
    (&["instagram"], "www.instagram.com", None),
    (&["linkedin", "linked in"], "www.linkedin.com", None),
    (&["tiktok", "tik tok"], "www.tiktok.com", Some("/search?q=")),
    (&["pinterest"], "www.pinterest.com", None),
    (
        &["stack overflow", "stackoverflow"],
        "stackoverflow.com",
        Some("/search?q="),
    ),
    (&["hacker news"], "news.ycombinator.com", None),
    (&["chatgpt", "chat gpt"], "chatgpt.com", None),
];
/// Endings that make a word with a dot in it an address. A file has one too,
/// and "notes.md" is no site.
const ENDINGS: &[&str] = &[
    "com", "org", "net", "io", "dev", "app", "co", "ai", "gg", "tv", "me", "edu", "gov", "info",
    "xyz", "fm", "eu", "us", "uk", "ca", "au", "de", "at", "ch", "fr", "es", "it", "nl", "be",
    "se", "no", "fi", "dk", "pl", "cz", "pt", "ie", "in", "jp", "kr", "br", "mx", "nz",
];

/// What a name leads to, in the form it is kept in: an address, or the name of
/// a folder. The same comes out for what came out before.
pub fn named(said: &str) -> Option<String> {
    Some(match find(said)? {
        Link::Web(address) => address,
        Link::Folder(folder) => format!("{} folder", FOLDERS.iter().find(|f| f.1 == folder)?.0),
    })
}
pub fn find(said: &str) -> Option<Link> {
    let said = said.trim().trim_end_matches(['.', '?', '!']);
    if said.len() > 2000 {
        return None;
    }
    let low = said.to_lowercase();
    let plain = low.strip_prefix("the ").unwrap_or(&low);
    let plain = plain.strip_prefix("my ").unwrap_or(plain);
    let folder = plain.strip_suffix(" folder");
    let is = |f: &&(&str, Folder)| match folder {
        Some(name) => f.0.trim_end_matches('s') == name.trim_end_matches('s'),
        // Bare, "music" is something to play, and the desktop has a key.
        None => f.0 == plain && !matches!(f.1, Folder::Music | Folder::Desktop),
    };
    if let Some((_, folder)) = FOLDERS.iter().find(is) {
        return Some(Link::Folder(*folder));
    }
    if folder.is_some() {
        return None;
    }
    if let Some(site) = SITES.iter().find(|s| s.0.contains(&plain)) {
        return Some(Link::Web(format!("https://{}", site.1)));
    }
    address(said).map(Link::Web)
}
/// What people call the site or the folder this leads to, where it is one of
/// those above.
pub fn names(to: &str) -> Vec<String> {
    let plain = |a: &str| a.trim_start_matches("www.").to_owned();
    match find(to) {
        Some(Link::Web(address)) => {
            let host = plain(address.trim_start_matches("https://").trim_end_matches('/'));
            let site = SITES.iter().find(|s| plain(s.1) == host);
            site.map_or(vec![], |s| s.0.iter().map(|n| n.to_string()).collect())
        }
        Some(Link::Folder(folder)) => {
            let known = FOLDERS.iter().filter(|f| f.1 == folder);
            known
                .flat_map(|f| [f.0.to_owned(), f.0.trim_end_matches('s').to_owned()])
                .collect()
        }
        None => vec![],
    }
}
/// "reddit.com", "www.reddit.com/r/rust", "reddit dot com" or a whole address.
fn address(said: &str) -> Option<String> {
    let said = said.replace(" dot ", ".").replace(" slash ", "/");
    let rest = match said.split_once("://") {
        Some((kind, rest)) => kind.eq_ignore_ascii_case("https").then_some(rest)?,
        None => &said,
    };
    let (host, path) = match rest.find(['/', '?', '#']) {
        Some(at) => rest.split_at(at),
        None => (rest, ""),
    };
    let host = host.to_ascii_lowercase();
    let labels: Vec<&str> = host.split('.').collect();
    let good = |l: &&str| {
        !l.is_empty()
            && l.len() < 64
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    // An address is handed to Windows as it stands.
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"/?#&=%._~+-,:@!".contains(&b);
    (labels.len() > 1
        && labels.iter().all(good)
        && ENDINGS.contains(labels.last()?)
        && path.bytes().all(plain))
    .then(|| format!("https://{host}{path}"))
}
/// A site that has a search of its own, by its name.
pub fn searchable(said: &str) -> Option<&'static str> {
    let low = said.trim().to_lowercase();
    let low = match low.as_str() {
        "the web" | "the internet" | "web" | "internet" => return None,
        other => other,
    };
    let site = SITES.iter().find(|s| s.0.contains(&low))?;
    site.2.map(|_| site.0[0])
}
/// The address of a search on a site that `searchable` named.
pub fn search(site: &str, text: &str) -> Option<String> {
    let (_, host, path) = SITES.iter().find(|s| s.0[0] == site)?;
    let text = text.trim();
    let mut out = format!("https://{host}{}", (*path)?);
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char)
        } else {
            out.push_str(&format!("%{b:02X}"))
        }
    }
    (!text.is_empty()).then_some(out)
}

#[test]
fn a_name_leads_to_a_site_or_to_a_folder() {
    for (said, to) in [
        ("YouTube", "https://www.youtube.com"),
        ("reddit.com", "https://reddit.com"),
        ("reddit dot com", "https://reddit.com"),
        (
            "GitHub.com/rust-lang/rust",
            "https://github.com/rust-lang/rust",
        ),
        ("my downloads folder", "downloads folder"),
        ("downloads", "downloads folder"),
        ("the document folder", "documents folder"),
        ("my music folder", "music folder"),
    ] {
        assert_eq!(named(said).as_deref(), Some(to), "{said}");
        assert_eq!(named(to).as_deref(), Some(to), "{to}");
    }
}
#[test]
fn nothing_else_opens() {
    for said in [
        "notepad.exe",
        "notes.md",
        "http://example.com",
        "file:///C:/Windows/notepad.exe",
        "ms-settings:display",
        r"C:\Windows",
        r"\\server\share",
        "https://user@example.com",
        "https://example.com:8080",
        "https://example.com/\"calc",
        "example.com & calc",
        "windows folder",
        "music",
        "desktop",
        "ended questions",
        "..",
        "",
    ] {
        assert_eq!(named(said), None, "{said}");
    }
}
#[test]
fn a_search_keeps_its_words_and_nothing_gets_out_of_it() {
    assert_eq!(
        search("youtube", "cats & dogs").as_deref(),
        Some("https://www.youtube.com/results?search_query=cats%20%26%20dogs")
    );
    assert_eq!(searchable("YouTube"), Some("youtube"));
    for no in ["gmail", "the web", "Europe"] {
        assert_eq!(searchable(no), None, "{no}");
    }
    assert_eq!(search("google", " "), None);
}
