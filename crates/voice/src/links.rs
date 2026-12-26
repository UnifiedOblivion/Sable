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
/// A site: its names, the one it is shown by first, where it opens, and where
/// its own search begins.
const SITES: &[(&[&str], &str, Option<&str>)] = &[
    (
        &["YouTube", "you tube"],
        "www.youtube.com",
        Some("/results?search_query="),
    ),
    (&["Google"], "www.google.com", Some("/search?q=")),
    (
        &["Gmail", "google mail"],
        "mail.google.com",
        Some("/mail/u/0/#search/"),
    ),
    (
        &["Google Drive"],
        "drive.google.com",
        Some("/drive/search?q="),
    ),
    (&["Google Docs"], "docs.google.com", None),
    (&["Google Calendar"], "calendar.google.com", None),
    (
        &["Google Maps", "maps on google"],
        "www.google.com/maps",
        Some("/search/"),
    ),
    (&["Google News"], "news.google.com", Some("/search?q=")),
    (&["Bing"], "www.bing.com", Some("/search?q=")),
    (
        &["DuckDuckGo", "duck duck go"],
        "duckduckgo.com",
        Some("/?q="),
    ),
    (
        &["Wikipedia"],
        "en.wikipedia.org",
        Some("/w/index.php?search="),
    ),
    (&["Reddit"], "www.reddit.com", Some("/search/?q=")),
    (&["GitHub", "git hub"], "github.com", Some("/search?q=")),
    (&["Amazon"], "www.amazon.com", Some("/s?k=")),
    (&["eBay"], "www.ebay.com", Some("/sch/i.html?_nkw=")),
    (&["Etsy"], "www.etsy.com", Some("/search?q=")),
    (&["Walmart"], "www.walmart.com", Some("/search?q=")),
    (&["IMDb"], "www.imdb.com", Some("/find/?q=")),
    (&["X", "twitter", "x.com"], "x.com", Some("/search?q=")),
    (&["Netflix"], "www.netflix.com", Some("/search?q=")),
    (&["Twitch"], "www.twitch.tv", Some("/search?term=")),
    (&["Vimeo"], "vimeo.com", Some("/search?q=")),
    (
        &["SoundCloud", "sound cloud"],
        "soundcloud.com",
        Some("/search?q="),
    ),
    (&["Facebook"], "www.facebook.com", Some("/search/top/?q=")),
    (&["Instagram"], "www.instagram.com", None),
    (
        &["LinkedIn", "linked in"],
        "www.linkedin.com",
        Some("/search/results/all/?keywords="),
    ),
    (&["TikTok", "tik tok"], "www.tiktok.com", Some("/search?q=")),
    (
        &["Pinterest"],
        "www.pinterest.com",
        Some("/search/pins/?q="),
    ),
    (
        &["Stack Overflow", "stackoverflow"],
        "stackoverflow.com",
        Some("/search?q="),
    ),
    (&["Hacker News"], "news.ycombinator.com", None),
    (&["ChatGPT", "chat gpt"], "chatgpt.com", None),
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
    if let Some(site) = site(plain) {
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
fn site(
    name: &str,
) -> Option<&'static (&'static [&'static str], &'static str, Option<&'static str>)> {
    // "X" alone is a letter, and "x" may be anything.
    let is = |n: &&str| n.eq_ignore_ascii_case(name) && n.len() > 1;
    SITES.iter().find(|s| s.0.iter().any(&is))
}
/// Whether an address is one of a site above, as it stands there.
pub fn is_listed(address: &str) -> bool {
    let plain = |a: &str| {
        a.trim_start_matches("https://")
            .trim_end_matches('/')
            .to_owned()
    };
    SITES.iter().any(|s| plain(s.1) == plain(address))
}
/// Whether an address is that of a site, and of no page in it.
pub fn is_home(address: &str) -> bool {
    let rest = address.trim_start_matches("https://").trim_end_matches('/');
    is_listed(address) || !rest.contains(['/', '?', '#'])
}
/// The name of a site as it writes it, by what somebody called it: "YouTube"
/// for "you tube" and for "youtube.com". Another one goes by its address.
pub fn title(said: &str) -> Option<String> {
    let Link::Web(address) = find(said)? else {
        return None;
    };
    let host = address.trim_start_matches("https://");
    let plain = |a: &str| {
        a.trim_start_matches("www.")
            .trim_end_matches('/')
            .to_owned()
    };
    let known = SITES.iter().find(|s| plain(s.1) == plain(host));
    Some(match known {
        Some(site) => site.0[0].to_owned(),
        None => plain(host.split(['/', '?', '#']).next().unwrap_or_default()),
    })
}
/// Where the words of a search go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Search {
    /// To the search of a site: its address, the name of the site, and what
    /// the addresses of its results have behind the host, where that is known.
    Site(String, String, Option<&'static str>),
    /// To the search engine of the browser, with these words.
    Web(String),
}
/// What the address of a result has behind its host. Only of sites that were
/// tried in a real browser.
const RESULTS: &[(&str, &str)] = &[("YouTube", "/watch?v=")];
/// `on` is a site as somebody called it. One without a search of its own is
/// searched by the engine, which can keep to one site.
pub fn searching(on: Option<&str>, text: &str) -> Option<Search> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let Some(on) = on else {
        return Some(Search::Web(text.to_owned()));
    };
    let Some(name) = title(on) else {
        return Some(Search::Web(format!("{text} {}", on.trim())));
    };
    Some(match search(&name, text) {
        Some(address) => {
            let mark = RESULTS.iter().find(|r| r.0 == name).map(|r| r.1);
            Search::Site(address, name, mark)
        }
        None => {
            let address = named(on)?;
            let host = address.trim_start_matches("https://");
            let host = host.split(['/', '?', '#']).next().unwrap_or_default();
            Search::Web(format!("site:{} {text}", host.trim_start_matches("www.")))
        }
    })
}
/// Whether the first result of a search there can be opened.
pub fn opens_first(on: &str) -> bool {
    title(on).is_some_and(|name| RESULTS.iter().any(|r| r.0 == name))
}
/// The search for a browser whose own engine cannot be reached.
pub fn by_google(words: &str) -> Option<String> {
    search("Google", words)
}
/// The address of a search on a site that has one of its own.
fn search(name: &str, text: &str) -> Option<String> {
    let (_, host, path) = site(name)?;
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
        search("YouTube", "cats & dogs").as_deref(),
        Some("https://www.youtube.com/results?search_query=cats%20%26%20dogs")
    );
    for no in ["instagram", "the web", "Europe", "x"] {
        assert_eq!(search(no, "cats"), None, "{no}");
    }
    assert_eq!(search("google", " "), None);
}
#[test]
fn a_site_goes_by_its_own_name_and_is_searched_there_or_by_the_engine() {
    for (said, is) in [
        ("you tube", Some("YouTube")),
        ("youtube.com", Some("YouTube")),
        ("https://www.youtube.com/", Some("YouTube")),
        ("twitter", Some("X")),
        ("allrecipes.com", Some("allrecipes.com")),
        ("my downloads", None),
        ("nonsense", None),
    ] {
        assert_eq!(title(said).as_deref(), is, "{said}");
    }
    let web = |words: &str| Some(Search::Web(words.into()));
    assert_eq!(
        searching(Some("youtube"), "lofi beats"),
        Some(Search::Site(
            "https://www.youtube.com/results?search_query=lofi%20beats".into(),
            "YouTube".into(),
            Some("/watch?v="),
        ))
    );
    assert_eq!(searching(None, " cake "), web("cake"));
    assert_eq!(
        searching(Some("allrecipes.com"), "cake"),
        web("site:allrecipes.com cake")
    );
    assert_eq!(
        searching(Some("instagram"), "cats"),
        web("site:instagram.com cats")
    );
    assert_eq!(searching(Some("Zara"), "jackets"), web("jackets Zara"));
    assert_eq!(searching(Some("youtube"), " "), None);
}
