//! Windows nobody reads for the person: programs that keep passwords and
//! codes, private browser windows, the pages of a browser that show passwords
//! and cards, what the person has excluded, and Sable's own.
//!
//! The words are in `sealed.tsv`, with the browser and the languages each was
//! read from: the language files of Chrome, Edge and Vivaldi, and the public
//! translations of Firefox and Brave. Nothing of it is looked up as Sable
//! runs. What a browser that is not among them calls a private window is not
//! known here, unless it uses the same words.
use std::sync::LazyLock;
use windows::Win32::UI::Accessibility::*;

/// One word a line: its kind, the word itself, and where it is from.
const TABLE: &str = include_str!("sealed.tsv");
struct Words {
    /// Stand alone in the last brackets of a title. Most of them mean other
    /// things as well: "(privat)" can be in the name of any page.
    brackets: Vec<&'static str>,
    /// Mean a private window wherever they stand.
    phrases: Vec<&'static str>,
    /// What a browser calls its password manager.
    managers: Vec<&'static str>,
    /// Its pages of passwords and of cards.
    pages: Vec<&'static str>,
}
static WORDS: LazyLock<Words> = LazyLock::new(|| {
    let of = |kind: &str| {
        TABLE
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .filter(|(k, _)| *k == kind)
            .filter_map(|(_, rest)| rest.split('\t').next())
            .collect()
    };
    Words {
        brackets: of("bracket"),
        phrases: of("phrase"),
        managers: of("manager"),
        pages: of("page"),
    }
});

/// Programs for passwords and codes, by their file without spaces and signs.
/// A longer name that begins like this is the same program: "KeePassXC".
const KEEPERS: &[&str] = &[
    "1password",
    "bitwarden",
    "dashlane",
    "enpass",
    "keepass",
    "keeweb",
    "lastpass",
    "nordpass",
    "protonpass",
    "roboform",
];
/// The same, where a longer name can be something else.
const KEEPERS_ALONE: &[&str] = &[
    // The other half of RoboForm.
    "identities",
    "robotaskbaricon",
    "2fast",
    "aegis",
    "authpass",
    "authy",
    "authydesktop",
    "buttercup",
    "enteauth",
    "ewallet",
    "gopassui",
    "keeper",
    "keeperdesktop",
    // Kaspersky's.
    "kpm",
    "msecure",
    "padloc",
    "passbolt",
    "passky",
    "passwarden",
    "project2fauwp",
    "psono",
    "pwsafe",
    "qtpass",
    "safeincloud",
    "splashid",
    // Sticky Password.
    "stpass",
    "strongbox",
    "truekey",
    "winauth",
    "yubioathdesktop",
    "zohovault",
    // The keys to somebody's money.
    "electrum",
    "exodus",
    "ledgerlive",
    "trezorsuite",
    // Windows' own question for a password or a PIN, and the list of what it
    // has kept.
    "credentialuibroker",
    "credwiz",
];
/// Browsers, by their file. Only they have pages of their own for passwords
/// and cards, and only of them a title is taken apart. One that is not here is
/// known by its field for addresses once its window is read.
pub fn browser(stem: &str) -> bool {
    matches!(
        stem,
        "360chrome"
            | "360se"
            | "arc"
            | "avastbrowser"
            | "avgbrowser"
            | "basilisk"
            | "brave"
            | "browser"
            | "ccleanerbrowser"
            | "chatgpt atlas"
            | "chrome"
            | "chromium"
            | "comet"
            | "dia"
            | "duckduckgo"
            | "epic"
            | "firefox"
            | "floorp"
            | "helium"
            | "icecat"
            | "iexplore"
            | "iridium"
            | "iron"
            | "k-meleon"
            | "librewolf"
            | "maxthon"
            | "mercury"
            | "msedge"
            | "mullvadbrowser"
            | "opera"
            | "palemoon"
            | "qqbrowser"
            | "seamonkey"
            | "sidekick"
            | "sleipnir"
            | "slimjet"
            | "sogouexplorer"
            | "supermium"
            | "thorium"
            | "ucbrowser"
            | "ulaa"
            | "vivaldi"
            | "waterfox"
            | "whale"
            | "zen"
    )
}

/// As the table has its words: small letters, plain brackets, and nothing
/// that takes no room. Browsers put soft hyphens and marks for the direction
/// into their names.
fn clean(title: &str) -> String {
    title
        .chars()
        .filter(|c| {
            !matches!(*c as u32, 0xAD | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2069 | 0xFEFF)
        })
        .map(|c| match c {
            '\u{A0}' | '\u{202F}' | '\u{3000}' => ' ',
            '（' => '(',
            '）' => ')',
            c => c,
        })
        .flat_map(char::to_lowercase)
        .collect()
}
/// The parts of a browser's title: the page, what it belongs to, the browser.
fn parts(title: &str) -> impl DoubleEndedIterator<Item = &str> {
    const BETWEEN: [&str; 7] = [" - ", " – ", " — ", " | ", " · ", " • ", ": "];
    let mut cuts: Vec<(usize, usize)> = BETWEEN
        .iter()
        .flat_map(|b| title.match_indices(b).map(|(at, b)| (at, at + b.len())))
        .collect();
    cuts.sort_unstable();
    let mut from = 0;
    let mut out = Vec::with_capacity(cuts.len() + 1);
    for (at, next) in cuts {
        if at >= from {
            out.push(&title[from..at]);
            from = next;
        }
    }
    out.push(&title[from..]);
    out.into_iter()
        // Some languages put the name of the page into quotes.
        .map(|p| p.trim_matches([' ', '"', '„', '“', '”', '«', '»']))
}
/// Whether a title says that the window is private.
fn private(title: &str, browser: bool) -> bool {
    if WORDS.phrases.iter().any(|w| title.contains(w)) {
        return true;
    }
    // Every window of these is.
    let last = parts(title).next_back().unwrap_or_default();
    if matches!(last, "tor browser" | "mullvad browser") {
        return true;
    }
    // A browser puts it behind everything else. In the name of a page the
    // same word is only a word.
    let Some((_, end)) = title.rsplit_once('(') else {
        return false;
    };
    let Some((inner, after)) = end.split_once(')') else {
        return false;
    };
    let over = if browser {
        parts(after).count() == 1
    } else {
        !after.contains(char::is_alphanumeric)
    };
    over && WORDS.brackets.contains(&inner.trim())
}
/// Whether a title is that of a browser's own page for passwords or cards.
fn keeps(title: &str) -> bool {
    parts(title).any(|part| {
        // At one end of it: "How online banking works" is a page to read.
        let banks = |b: &&str| part.starts_with(b) || part.ends_with(b);
        WORDS.pages.contains(&part)
            || BANKING.iter().any(banks)
            || VAULT_NAMES.contains(&part)
            || WORDS.managers.iter().any(|m| {
                part == *m
                    // "Googlov", as Slovenian has it.
                    || part.contains(m) && (part.contains("googl") || part.contains("microsoft"))
            })
    })
}
/// What the pages of a bank call themselves for whoever has an account there.
/// "Bank" and "account" alone are on far too many others. It is no promise:
/// many banks say none of this.
const BANKING: &[&str] = &[
    "online banking",
    "online-banking",
    "onlinebanking",
    "internet banking",
    "internet-banking",
    "internetbanking",
    "mobile banking",
    "net banking",
    "netbanking",
    "e-banking",
    "ebanking",
    "home banking",
    "homebanking",
    "banca online",
    "banca en línea",
    "banca electrónica",
    "banque en ligne",
    "banque à distance",
    "internetbankieren",
    "internet bankieren",
    "bankowość internetowa",
    "bankowość elektroniczna",
    "internet bankacılığı",
    "internetbanken",
    "nettbank",
    "netbank",
    "verkkopankki",
    "интернет-банк",
    "онлайн-банк",
    "网上银行",
    "網上銀行",
    "インターネットバンキング",
    "ネットバンキング",
    "인터넷뱅킹",
];
/// What a password app calls its own page in a browser, and the small window
/// of its extension.
const VAULT_NAMES: &[&str] = &[
    "1password",
    "bitwarden",
    "bitwarden web vault",
    "dashlane",
    "enpass",
    "keepassxc-browser",
    "keeper vault",
    "lastpass",
    "lastpass vault",
    "my lastpass vault",
    "nordpass",
    "proton pass",
    "roboform",
    "vaultwarden",
    "vaultwarden web vault",
    "zoho vault",
];
/// Whether the title of a window that turned out to be a browser is one that
/// nobody reads, as [`sealed`] has it for those it knows by their program.
pub fn sealed_page(title: &str) -> bool {
    let title = clean(title);
    private(&title, true) || keeps(&title)
}

/// Whether the title of a browser's window says that it is a private one.
pub fn is_private(title: &str) -> bool {
    private(&clean(title), true)
}
/// The same, by what a browser says only inside of its window. Chrome has it
/// behind the name of the view that everything stands in. Vivaldi has a sign
/// before the address, which is called the same in every language. `None`
/// where Vivaldi shows no address, as in full screen, or has drawn nothing yet
/// that can be read.
pub fn inside(
    uia: &IUIAutomation,
    root: &IUIAutomationElement,
    exe: &str,
) -> windows::core::Result<Option<bool>> {
    let find = |of: &IUIAutomationElement, class: &str, part: bool, scope| unsafe {
        let how = match part {
            true => PropertyConditionFlags_MatchSubstring,
            false => PropertyConditionFlags_None,
        };
        let class = windows::core::BSTR::from(class).into();
        let is = uia.CreatePropertyConditionEx(UIA_ClassNamePropertyId, &class, how)?;
        match of.FindFirst(scope, &is) {
            Ok(el) => Ok(Some(el)),
            // Nothing found is no element at all.
            Err(e) if e.code().is_ok() => Ok(None),
            Err(e) => Err(e),
        }
    };
    if exe == "vivaldi" {
        // The bar comes before the page, which can be long.
        let bar = find(root, "toolbar-addressbar", true, TreeScope_Descendants)?;
        let Some(bar) = bar else { return Ok(None) };
        let sign = "UrlBar-PrivateWindowIndicator";
        if find(&bar, sign, false, TreeScope_Descendants)?.is_some() {
            return Ok(Some(true));
        }
        // In full screen, and where it is turned off, the bar is still there
        // without the sign, and takes no room.
        let place = unsafe { bar.CurrentBoundingRectangle()? };
        let seen = place.right > place.left && place.bottom > place.top;
        return Ok(seen.then_some(false));
    }
    let view = find(root, "BrowserRootView", false, TreeScope_Children)?;
    let name = match view {
        Some(view) => unsafe { view.CurrentName()? }.to_string(),
        None => return Ok(Some(false)),
    };
    Ok(Some(is_private(&name)))
}

/// By program and by title. Dictation, Ask and the hands all go by this.
pub fn sealed(exe: &str, title: &str, password: bool, excluded: &[String]) -> bool {
    let stem = exe.to_lowercase();
    let stem = stem.strip_suffix(".exe").unwrap_or(&stem);
    let key: String = stem.chars().filter(|c| c.is_alphanumeric()).collect();
    if password
        || key.is_empty()
        || stem == "sable"
        || KEEPERS.iter().any(|k| key.starts_with(k))
        || KEEPERS_ALONE.contains(&key.as_str())
        // "Kaspersky Password Manager", "Proton Authenticator" and whatever
        // else is called by what it does.
        || key.contains("password")
        || key.contains("authenticator")
    {
        return true;
    }
    if excluded
        .iter()
        .any(|x| x.to_lowercase().trim_end_matches(".exe") == stem)
    {
        return true;
    }
    let (title, browser) = (clean(title), browser(stem));
    private(&title, browser) || browser && keeps(&title)
}
/// Where passwords, cards and the accounts of some large banks are on the web,
/// by host and the start of the path.
const VAULTS: &[&str] = &[
    "account.microsoft.com/billing",
    "app.dashlane.com",
    "app.enpass.io",
    "app.nordpass.com",
    "connect.secure.wellsfargo.com",
    "icloud.com/passwords",
    "lastpass.com/vault",
    "lastpass.eu/vault",
    "myaccounts.capitalone.com",
    "online.citi.com",
    "online.roboform.com",
    "pass.proton.me",
    "passwords.google.com",
    "pay.google.com",
    "paypal.com/myaccount",
    "secure.bankofamerica.com",
    "secure.chase.com",
    "vault.bitwarden.com",
    "vault.bitwarden.eu",
    "wallet.google.com",
];
/// The same for an account at a bank, by how banks call the place for it.
fn bank(host: &str, path: &str) -> bool {
    const CALLED: [&str; 8] = [
        "onlinebank",
        "online-bank",
        "internetbank",
        "netbank",
        "net-bank",
        "nettbank",
        "homebank",
        "mobilebank",
    ];
    const BEGINS: [&str; 5] = ["ebank", "e-bank", "ibank", "banking", "webbank"];
    let mut labels = host.split('.');
    host.ends_with(".bank")
        || labels.any(|l| {
            CALLED.iter().any(|c| l.contains(c)) || BEGINS.iter().any(|b| l.starts_with(b))
        })
        || path
            .split(['/', '?', '#'])
            .any(|p| CALLED.iter().chain(&BEGINS[..2]).any(|c| p.starts_with(c)))
}
/// The same on whatever host of theirs: every company has one of its own, and
/// every country.
fn vault(host: &str, path: &str) -> bool {
    let first = host.split('.').next().unwrap_or("");
    let of = |name: &str| {
        host.split('.')
            .nth_back(1)
            .is_some_and(|part| part == name)
            // "keepersecurity.com.au"
            || host.contains(&format!("{name}.com.")) && host.split('.').count() <= 4
    };
    let help = ["blog", "support", "developer", "releases", "status"].contains(&first);
    if of("1password") {
        return host.split('.').count() > 2 && !help;
    }
    of("keepersecurity") && path.starts_with("/vault")
        || first == "vault" && of("zoho")
        // Bitwarden's page on a server of somebody's own.
        || path.starts_with("/#/vault")
        || path.starts_with("/#/sends")
}
/// Whether an address is that of a page nobody reads for the person. This
/// needs no language: the pages of a browser itself are `chrome://settings/
/// payments` everywhere.
pub fn page(address: &str) -> bool {
    let address = address.trim().to_lowercase();
    let Some((scheme, rest)) = address.split_once(':') else {
        return false;
    };
    let rest = rest.trim_start_matches('/');
    if matches!(scheme, "http" | "https") {
        let (host, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
        // Without the name to sign in with, and without its door.
        let host = host.rsplit('@').next().unwrap_or(host);
        let host = host.split(':').next().unwrap_or(host);
        let host = host.trim_end_matches('.').trim_start_matches("www.");
        let rest = format!("{host}{path}");
        return vault(host, path)
            || bank(host, path)
            || VAULTS.iter().any(|v| {
                rest.strip_prefix(v)
                    .is_some_and(|after| after.is_empty() || after.starts_with(['/', '?', '#']))
            });
    }
    if matches!(
        scheme,
        "file" | "data" | "blob" | "ftp" | "view-source" | "javascript"
    ) {
        return false;
    }
    [
        "password",
        "passkey",
        "payment",
        "wallet",
        "autofill",
        "logins",
        "creditcard",
        // Firefox has its passwords and cards there.
        "preferences#privacy",
    ]
    .iter()
    .any(|w| rest.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: &[String] = &[];
    /// Titles as the browsers make them in every language they come in: the
    /// browser, the language, the title.
    const PRIVATE: &str = include_str!("tests/private.tsv");
    const PAGES: &str = include_str!("tests/pages.tsv");
    fn rows(table: &'static str) -> impl Iterator<Item = [&'static str; 3]> {
        table.lines().map(|line| {
            let mut row = line.split('\t');
            [(); 3].map(|_| row.next().unwrap())
        })
    }

    #[test]
    fn the_table_has_its_words_as_titles_are_compared() {
        let mut count = 0;
        for line in TABLE.lines() {
            let row: Vec<_> = line.split('\t').collect();
            assert_eq!(row.len(), 3, "{line}");
            assert!(["bracket", "phrase", "manager", "page"].contains(&row[0]));
            assert_eq!(clean(row[1]), row[1], "{line}");
            assert!(row[1].chars().count() > 1, "{line}");
            count += 1;
        }
        let w = &*WORDS;
        let all = [&w.brackets, &w.phrases, &w.managers, &w.pages];
        assert_eq!(all.map(|l| l.len()).iter().sum::<usize>(), count);
        assert!(all.iter().all(|l| l.len() > 60));
    }
    #[test]
    fn a_private_window_is_sealed_in_every_language() {
        let mut open = vec![];
        let mut seen = std::collections::BTreeMap::<&str, usize>::new();
        for [exe, language, title] in rows(PRIVATE) {
            *seen.entry(exe).or_default() += 1;
            if !sealed(exe, title, false, NONE) {
                open.push((exe, language, title));
            }
        }
        println!("{seen:?}");
        assert!(open.is_empty(), "{open:#?}");
        assert_eq!(seen.len(), 5);
        assert!(seen.values().all(|n| *n > 50));
        // Every window of these is private, whatever it says of itself.
        assert!(sealed("firefox", "News — Tor Browser", false, NONE));
        assert!(sealed("mullvadbrowser", "Mullvad Browser", false, NONE));
    }
    #[test]
    fn a_page_of_passwords_or_cards_is_sealed_in_every_language() {
        let mut open = vec![];
        for [exe, language, title] in rows(PAGES) {
            if !sealed(exe, title, false, NONE) {
                open.push((exe, language, title));
            }
        }
        assert!(open.is_empty(), "{open:#?}");
        for address in [
            "chrome://password-manager/passwords",
            "chrome://settings/payments",
            "edge://settings/autofill/passwords",
            "edge://wallet/paymentmethods",
            "brave://settings/autofill",
            "about:logins",
            "about:preferences#privacy",
            "https://vault.bitwarden.com/#/vault",
            "https://passwords.google.com/",
        ] {
            assert!(page(address), "{address}");
        }
    }
    /// The other side: what people have open all day stays open.
    #[test]
    fn everyday_windows_are_not_sealed() {
        for (exe, title) in [
            ("discord", "#general | Friends - Discord"),
            ("notepad", "release notes.txt - Notepad"),
            ("chrome", "Inbox (12) - Mail - Google Chrome"),
            (
                "chrome",
                "Familie (privat) - Google Kalender - Google Chrome",
            ),
            ("chrome", "Gizli bahçe - Google Chrome"),
            ("chrome", "Settings - Appearance - Google Chrome"),
            (
                "chrome",
                "Best password managers of 2026 - News - Google Chrome",
            ),
            (
                "chrome",
                "Private equity (finance) - Wikipedia - Google Chrome",
            ),
            ("firefox", "Anonymní alkoholici — Mozilla Firefox"),
            ("firefox", "Einstellungen — Mozilla Firefox"),
            (
                "msedge",
                "Start and 2 more pages - Personal - Microsoft Edge",
            ),
            ("brave", "Private life of plants - Brave"),
            ("outlook", "Kalender (privat) - Outlook"),
            ("slack", "secret-santa (Private channel) - Acme - Slack"),
            ("winword", "Passwords.docx - Word"),
            ("explorer", "Privat"),
            ("keeperfx", "KeeperFX"),
            ("code", "auth.rs - sable - Visual Studio Code"),
        ] {
            assert!(!sealed(exe, title, false, NONE), "{exe}: {title}");
        }
        for address in [
            "https://github.com/settings/passwords-are-fun",
            "https://www.bitwarden.com/pricing",
            "https://evil.example/?to=chrome://password-manager",
            "chrome://newtab/",
            "chrome://settings/appearance",
            "about:preferences#home",
            "file:///C:/notes/passwords.txt",
            "",
        ] {
            assert!(!page(address), "{address}");
        }
    }
    #[test]
    fn review_who_is_sealed() {
        let mut open = vec![];
        for (exe, title) in [
            ("keeperpasswordmanager.exe", "Keeper"),
            ("KeeWeb.exe", "KeeWeb"),
            ("authy desktop.exe", "Authy"),
            ("proton authenticator.exe", "Proton Authenticator"),
            ("chrome.exe", "Password Manager - Google Chrome"),
            ("chrome.exe", "Bank - Google Chrome (Inkognitó)"),
            ("1password.exe", ""),
            // A page may call itself what it likes, before what the browser
            // says behind it.
            (
                "chrome.exe",
                "a (b) - Google Chrome - Google Chrome (Inkognitó)",
            ),
            (
                "chrome.exe",
                "Bank (1) - Google Chrome\u{200E} （シークレット）",
            ),
            ("CHROME.EXE", "Bank - Google Chrome (\u{202B}خاص\u{202C})"),
            ("chrome.exe", "Vaults | Bitwarden Web vault - Google Chrome"),
            ("msedge.exe", "Bitwarden"),
        ] {
            if !sealed(exe, title, false, NONE) {
                open.push((exe, title))
            }
        }
        assert!(open.is_empty(), "{open:?}");
    }
    /// The attack: the same pages in browsers off the list, on a server of
    /// one's own and under the name of a company.
    #[test]
    fn again_other_ways_in() {
        for (exe, title) in [
            ("slimjet", "Passwords - Settings - Slimjet"),
            ("maxthon", "Password Manager - Maxthon"),
            ("helium", "Google Password Manager - Helium"),
            ("dia", "Passwords - Settings - Dia"),
            ("chatgpt atlas", "Passwords - Settings - ChatGPT Atlas"),
            // Before the name of the browser it may be the page's own word,
            // as in "Our group (Private)", so that one stays open.
            ("qqbrowser", "Example - QQ (Private)"),
            ("chrome", "Vaultwarden Web Vault - Google Chrome"),
            ("chrome", "Vaults | Bitwarden - Google Chrome"),
            ("icloudpasswords", "iCloud Passwords"),
            ("strongbox", "Strongbox"),
            ("passwordsafe", "x"),
            ("ledger live", "Ledger Live"),
            ("exodus", "Exodus"),
            ("aegis", "Aegis"),
            ("stickypassword", "Sticky Password"),
            ("nordpass", "x"),
            ("zohovault", "Zoho Vault"),
        ] {
            assert!(sealed(exe, title, false, NONE), "{exe}: {title}");
        }
        // One nobody has heard of, once its window has a field for addresses.
        for title in [
            "Passwords - Settings - Newbrowser",
            "Bank - Newbrowser (Incognito)",
            "Vaultwarden Web Vault - Newbrowser",
        ] {
            assert!(!sealed("newbrowser", title, false, NONE) || title.contains("Incognito"));
            assert!(sealed_page(title), "{title}");
        }
        assert!(!sealed_page("News of today - Newbrowser"));
        for address in [
            "https://mycompany.1password.com/vaults/all",
            "https://my.1password.com/vaults",
            "https://my.1password.eu",
            "https://vault.example.org/#/vault",
            "https://me@vault.example.org:8443/#/vault?type=card",
            "chrome://password-manager/passwords",
            "edge://wallet/passwords",
            "about:logins",
            "brave://settings/payments",
            "https://keepersecurity.com/vault/#",
            "https://keepersecurity.com.au/vault",
            "https://govcloud.keepersecurity.us/vault",
            "https://www.icloud.com/passwords/",
            "https://account.microsoft.com/billing/payments",
            "https://vault.zoho.eu/online/main",
            "https://anna@passwords.google.com/",
        ] {
            assert!(page(address), "{address}");
        }
        for address in [
            "https://1password.com/pricing",
            "https://support.1password.com/",
            "https://blog.1password.com/news",
            "https://passwords.google.com.evil.example/",
            "https://www.icloud.com/photos",
            "https://account.microsoft.com/devices",
            "https://example.org/vault",
            "https://example.org/#/settings",
        ] {
            assert!(!page(address), "{address}");
        }
    }
    #[test]
    fn an_account_at_a_bank_is_sealed_and_a_page_about_banks_is_not() {
        for title in [
            "Online Banking - Checking account - Google Chrome",
            "Sign in to Online Banking | First Example Bank - Google Chrome",
            "Online-Banking Anmeldung - Sparkasse Beispiel - Google Chrome",
            "Banque en ligne - Banque Exemple - Google Chrome",
        ] {
            assert!(sealed("chrome", title, false, NONE), "{title}");
            assert!(!sealed("notepad", title, false, NONE), "{title}");
        }
        for title in [
            "Your Account - Amazon - Google Chrome",
            "World Bank Open Data - Google Chrome",
            "Power bank 20000 mAh - Google Chrome",
            "How online banking works, explained - Google Chrome",
            "Account settings - GitHub - Google Chrome",
        ] {
            assert!(!sealed("chrome", title, false, NONE), "{title}");
        }
        for address in [
            "https://onlinebanking.example.com/accounts",
            "https://banking.example.de/portal",
            "https://www.example.com/online-banking/accounts",
            "https://accounts.example.bank/",
            "https://secure.chase.com/web/auth/dashboard",
            "https://www.paypal.com/myaccount/summary",
        ] {
            assert!(page(address), "{address}");
        }
        for address in [
            "https://www.worldbank.org/en/home",
            "https://www.foodbank.org/",
            "https://github.com/settings/billing",
            "https://www.thebank.example/news",
            "https://en.wikipedia.org/wiki/Online_banking",
            "https://www.amazon.com/power-bank/s?k=bank",
        ] {
            assert!(!page(address), "{address}");
        }
    }
    #[test]
    fn who_keeps_passwords_is_sealed_by_its_program() {
        for exe in [
            "1password.exe",
            "1Password-beta.exe",
            "Bitwarden.exe",
            "KeePass.exe",
            "KeePassXC.exe",
            "KeeWeb.exe",
            "keeperpasswordmanager.exe",
            "Keeper.exe",
            "Authy Desktop.exe",
            "Proton Pass.exe",
            "Proton Authenticator.exe",
            "Yubico Authenticator.exe",
            "Kaspersky Password Manager.exe",
            "PasswordDepot17.exe",
            "stpass.exe",
            "pwsafe.exe",
            "CredentialUIBroker.exe",
            "sable.exe",
            "",
        ] {
            assert!(sealed(exe, "", false, NONE), "{exe}");
        }
        assert!(sealed("notes.exe", "", false, &["Notes".into()]));
        assert!(sealed("notes.exe", "", true, NONE));
    }
}
