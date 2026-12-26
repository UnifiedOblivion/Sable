//! Something in a browser: a page or a search in a tab of its own, the first
//! result of that, and the tabs that are open. The browser is the one that was
//! named, or else the one in front, or else the one Windows opens links with.
use super::{already, done, not, pc::*, players::barred, unseen, work::*};
use platform_win::{
    discovery::Application,
    hands::{
        browser::{meant, short, Closed, First, Steer, Steered, Tab, To},
        is_browser, Why,
    },
};
use voice::{
    acts::{Outcome, Web},
    apps::{self, Among},
    links::{self, Link, Search},
    task::asks::quoted,
};

/// How many windows of a browser are looked through for a tab.
const WINDOWS: usize = 6;

struct Browser {
    app: Application,
    /// Those that are open, the one on top first. A shortcut of its own can be
    /// how it is started, and has none of them.
    windows: Vec<Window>,
    /// Windows opens links with it.
    usual: bool,
}
impl Browser {
    /// Its windows, the one in front as Ask began before all others.
    fn windows(&self, here: &Here) -> Vec<Window> {
        let mut windows = self.windows.clone();
        let front = here.front.as_ref().map(|w| w.window);
        windows.sort_by_key(|w| Some(*w) != front);
        windows
    }
}
/// The windows of a program, whatever starts it.
fn windows_by(apps: &[Application], program: &Application) -> Vec<Window> {
    let mut windows = vec![];
    for app in apps {
        if app.id == program.id
            || !app.executable.is_empty() && app.executable == program.executable
        {
            let new = app.windows.iter().filter(|w| !windows.contains(*w));
            let new: Vec<Window> = new.copied().collect();
            windows.extend(new)
        }
    }
    windows
}
/// The browser that is meant. `open`: only one that has a window can do it.
fn browser(here: &Here, said: Option<&str>, open: bool) -> Result<Option<Browser>, Not> {
    let is = |app: &Application| is_browser(&apps::effective_exe_stem(app));
    let default = here.pc.browser().unwrap_or_default();
    let usual = |app: &Application| {
        !default.is_empty() && app.executable.eq_ignore_ascii_case(default.as_str())
    };
    let of = |app: &Application| Browser {
        app: app.clone(),
        windows: windows_by(here.known().entries(), app),
        usual: usual(app),
    };
    if let Some(said) = said {
        let (name, app) = here.app(said, Among::Installed)?;
        return match is(app) {
            true => Ok(Some(of(app))),
            // Of one from the Microsoft Store it is not known which program it
            // is. It can be a browser all the same.
            false if app.source == "MSIX" && app.executable.is_empty() => {
                Err(not(&format!("Sable can’t open pages in {name}")).into())
            }
            false => Err(not(&format!("{name} isn’t a browser")).into()),
        };
    }
    let all: Vec<&Application> = here.known().entries().iter().filter(|a| is(a)).collect();
    let front = here.front.as_ref().filter(|w| here.pc.same(w));
    let front = front.and_then(|w| all.iter().find(|a| a.windows.contains(&w.window)));
    let runs = |app: &&&Application| !app.windows.is_empty();
    let found = front
        .or_else(|| all.iter().find(|a| usual(a) && runs(a)))
        .or_else(|| match open {
            true => all.iter().find(runs),
            false => all.iter().find(|a| usual(a)),
        });
    Ok(found.map(|app| of(app)))
}
/// Nothing is done for words that were said in front of a private window. What
/// Sable opens comes in a normal one, into its history and its account.
fn not_private(here: &Here, browser: Option<&Browser>) -> Result<(), Not> {
    let front = here.front.as_ref().map(|w| w.window);
    let theirs = |b: &Browser| front.filter(|w| b.windows.contains(w));
    let Some(front) = browser.and_then(theirs) else {
        return Ok(());
    };
    match here.pc.private(front, here.in_apps, &here.terms()) {
        Ok(false) => Ok(()),
        Ok(true) => {
            let says = "Sable doesn’t work in private windows. \
                        Switch to a normal window and try again";
            Err(not(says).into())
        }
        // Closed meanwhile: there is nothing to give away.
        Err(Why::Gone) => Ok(()),
        // It can be one. What was said there stays there.
        Err(why) => Err(super::work::no(why).into()),
    }
}
/// The words for the search engine of a browser, as it takes them when it is
/// started. They cannot end the quotes they stand in. The way of Chromium was
/// tried in Chrome and in Vivaldi, that of Firefox is the one it documents.
fn for_its_engine(app: &Application, words: &str) -> Option<String> {
    let words: String = words
        .chars()
        .map(|c| match c {
            '"' | '\\' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let words = words.split_whitespace().collect::<Vec<_>>().join(" ");
    match apps::effective_exe_stem(app).as_str() {
        _ if words.is_empty() => None,
        "chrome" | "chromium" | "msedge" | "vivaldi" | "brave" | "thorium" | "supermium"
        | "iridium" => Some(format!("\"? {words}\"")),
        "firefox" | "librewolf" | "waterfox" | "floorp" | "zen" => {
            Some(format!("-search \"{words}\""))
        }
        _ => None,
    }
}

/// What was opened: whether it was seen to come, and in which window.
struct Opened {
    there: bool,
    window: Option<Window>,
}
enum Goes<'a> {
    Address(&'a str),
    Words(&'a str),
}
/// Hands an address or a search to the browser, which opens a tab for it.
fn go(here: &Here, browser: Option<&Browser>, to: Goes) -> Result<Opened, Not> {
    not_private(here, browser)?;
    let before = here.pc.front();
    let titled = |w: &Window| (*w, here.pc.title(*w));
    let titles: Vec<_> = browser.map_or(vec![], |b| b.windows.iter().map(titled).collect());
    let by_google;
    let started = match (browser, &to) {
        (Some(b), Goes::Address(address)) if !b.usual => here.pc.browse(&b.app, address),
        (_, Goes::Address(address)) => here.pc.open(address),
        (b, Goes::Words(words)) => match b.and_then(|b| for_its_engine(&b.app, words)) {
            Some(words) => here.pc.browse(&b.expect("it has an engine").app, &words),
            None => {
                by_google = links::by_google(words).unwrap_or_default();
                match b.filter(|b| !b.usual) {
                    Some(b) => here.pc.browse(&b.app, &by_google),
                    None => here.pc.open(&by_google),
                }
            }
        },
    };
    if !started {
        let name = browser.map_or("the browser", |b| &b.app.name);
        return Err(not(&format!("Windows couldn’t open {name}")).into());
    }
    let Some(browser) = browser else {
        let there = here.until(OPENS, LOOK, || here.pc.front() != before)?;
        let window = there.then_some(here.pc.front().window);
        return Ok(Opened { there, window });
    };
    let windows = || {
        let mut all = here.known().entries().to_vec();
        here.pc.windows(&mut all);
        windows_by(&all, &browser.app)
    };
    // One that is new, or that shows something else than before. The next song
    // or one more mail in another window is no sign of it.
    let shows = |w: Window| {
        let was = titles.iter().find(|(known, _)| *known == w);
        was.is_none_or(|(_, title)| here.pc.title(w) != *title)
    };
    let seen = std::cell::Cell::new(before);
    let there = here.until(OPENS, LOOK, || {
        let now = here.pc.front();
        // To ask for all windows takes longer.
        now != seen.replace(now) && windows().contains(&now.window) && shows(now.window)
    })?;
    // It may be starting.
    here.until(STARTS, LOOK * 4, || !windows().is_empty())?;
    let (windows, now) = (windows(), here.pc.front().window);
    let window = windows.iter().find(|w| **w == now).or(windows.first());
    if let Some(window) = window {
        come(here, *window)?
    }
    let came = |w: &Window| here.pc.front().window == *w && shows(*w);
    Ok(Opened {
        there: there || window.is_some_and(came),
        window: window.copied(),
    })
}
/// Has a window come to the front, where it is not there.
fn come(here: &Here, window: Window) -> Result<(), Not> {
    if here.pc.front().window != window {
        here.pc.forward(window);
        here.until(FOLLOWS, LOOK, || here.pc.front().window == window)?;
    }
    Ok(())
}
/// An address in the browser that is meant. `name` is what it is called.
pub fn page(here: &Here, said: Option<&str>, address: &str, name: &str) -> Result<Worked, Not> {
    let browser = browser(here, said, false)?;
    let opened = go(here, browser.as_ref(), Goes::Address(address))?;
    let on = match (said, &browser) {
        (Some(_), Some(b)) => format!(" in {}", b.app.name),
        _ => String::new(),
    };
    let worked: Worked = match opened.there {
        true => done(format!("{name} is open{on}")),
        false => unseen(format!("Windows is opening {name}{on}")),
    }
    .into();
    Ok(match (said, browser) {
        (Some(_), Some(b)) => worked.of(&b.app.name),
        _ => worked,
    })
}

pub fn web(here: &Here, said: Option<&str>, what: &Web) -> Result<Worked, Not> {
    match what {
        Web::Open(to) => match links::find(to) {
            Some(Link::Web(address)) => {
                let name = links::title(&address).unwrap_or(to.clone());
                page(here, said, &address, &name)
            }
            _ => Ok(not(&format!("Couldn’t find a site named {to}")).into()),
        },
        Web::Search { site, text, first } => search(here, said, site.as_deref(), text, *first),
        Web::Show => match browser(here, said, false)? {
            Some(browser) => Ok(bring(here, &browser.app)?.of(&browser.app.name)),
            None => none(),
        },
        Web::WhichTab => Ok(
            not("Couldn’t tell which tab you meant, so nothing was closed. \
             Switch to it and say “close this tab”")
            .into(),
        ),
        what => {
            let Some(browser) = browser(here, said, true)? else {
                // A tab of a site can still be opened where nothing is.
                return match what {
                    Web::Tab(name) => instead(here, None, name),
                    _ => none(),
                };
            };
            not_private(here, Some(&browser))?;
            let name = browser.app.name.clone();
            Ok(tabs(here, browser, what)?.of(&name))
        }
    }
}
fn none() -> Result<Worked, Not> {
    Ok(not("Couldn’t find an open browser").into())
}

fn search(
    here: &Here,
    said: Option<&str>,
    site: Option<&str>,
    text: &str,
    first: bool,
) -> Result<Worked, Not> {
    let Some(to) = links::searching(site, text) else {
        return Ok(not("There’s nothing to search for").into());
    };
    let browser = browser(here, said, false)?;
    let goes = match &to {
        Search::Site(address, ..) => Goes::Address(address),
        Search::Web(words) => Goes::Words(words),
    };
    let opened = go(here, browser.as_ref(), goes)?;
    let of = |worked: Worked| match &browser {
        Some(b) => worked.of(&b.app.name),
        None => worked,
    };
    let on = match &to {
        Search::Site(_, name, _) => name.as_str(),
        Search::Web(_) => "the web",
    };
    let text = quoted(text);
    let shown = format!("Searched {on} for {text}");
    if !first {
        return Ok(of(match opened.there {
            true => done(shown),
            false => unseen(format!("Searching {on} for {text}")),
        }
        .into()));
    }
    // The results are there in any case, and only that is told where none of
    // them can be opened.
    let (address, mark) = match &to {
        Search::Site(address, _, Some(mark)) => (address, *mark),
        _ => {
            let says = format!("{shown}, but Sable can’t open a result there yet");
            return Ok(of(unseen(says).into()));
        }
    };
    if !here.in_apps {
        let says = format!(
            "{shown}. Turn on “Work inside apps” in Settings → Ask to open the first result"
        );
        return Ok(of(unseen(says).into()));
    }
    let Some(window) = opened.window else {
        return Ok(of(unseen(format!("Searching {on} for {text}")).into()));
    };
    Ok(of(
        match here.pc.first(window, address, mark, &here.terms()) {
            Ok(First::Opened { name, seen: true }) => {
                done(format!("Opened {} on {on}", quoted(&name)))
            }
            Ok(First::Opened { name, seen: false }) => {
                unseen(format!("Opening {} on {on}", quoted(&name)))
            }
            Ok(First::NoPage) => unseen(format!("{shown}, but the results didn’t load in time")),
            Ok(First::NoResult) => unseen(format!("{shown}, but found no result to open")),
            Ok(First::Stopped) => Outcome::Stopped,
            Err(why) => {
                #[cfg(test)]
                println!("the first result: {why:?}");
                let _ = why;
                unseen(format!("{shown}, but couldn’t open the first result"))
            }
        }
        .into(),
    ))
}

/// Where no tab is called that: the site of that name in a new one. Only a
/// site that Sable knows, and never an address: they asked for a tab, and
/// nobody has seen where that would lead.
fn instead(here: &Here, said: Option<&str>, name: &str) -> Result<Worked, Not> {
    match links::find(name) {
        Some(Link::Web(address)) if links::is_listed(&address) => {
            let title = links::title(&address).unwrap_or(name.to_owned());
            page(here, said, &address, &title)
        }
        _ => Ok(missing(name).into()),
    }
}
/// It can be there all the same: Chrome tells of no tab that it has no room
/// for.
fn missing(name: &str) -> Outcome {
    not(&format!("Couldn’t find a tab called {}", quoted(name)))
}
fn tabs(here: &Here, browser: Browser, what: &Web) -> Result<Worked, Not> {
    let name = &browser.app.name;
    let windows = browser.windows(here);
    if *what == Web::NewTab && windows.is_empty() {
        return bring(here, &browser.app);
    }
    let Some(window) = windows.first().copied() else {
        return match what {
            Web::Tab(tab) => instead(here, Some(name), tab),
            _ => Ok(not(&format!("{name} has no open window")).into()),
        };
    };
    if !here.in_apps && what.inside() {
        return Ok(barred("control tabs or pages", name).into());
    }
    let terms = here.terms();
    let steer = |window, what| here.pc.steer(window, what, &terms);
    let told = |came: Result<Steered, Why>, yes: &str, no: String| -> Worked {
        match came {
            Ok(Steered::Did) => done(yes.into()),
            Ok(Steered::Not) => not(&no),
            Ok(Steered::Asks) => asks_first(name),
            Ok(Steered::Unseen) => unseen(format!("Couldn’t confirm that {name} did it")),
            Ok(Steered::Stopped) => Outcome::Stopped,
            Err(why) => super::work::no(why),
        }
        .into()
    };
    // A tab that counts its messages can be called something else between two
    // looks, and is looked for once more.
    let mut looks = 2;
    Ok(match what {
        Web::NewTab => {
            come(here, window)?;
            let no = format!("{name} didn’t open a new tab");
            told(steer(window, Steer::NewTab), "Opened a new tab", no)
        }
        // They see what goes, and read what it was called.
        Web::CloseTab(None) => {
            come(here, window)?;
            closed_told(here.pc.close_tab(window, None, &terms), name).into()
        }
        Web::CloseTab(Some(tab)) => loop {
            looks -= 1;
            let (window, full) = match find(here, &windows, tab, true)? {
                Found::One(window, full) => (window, full),
                Found::Missing => break missing(tab).into(),
                found => break found_told(found, name),
            };
            come(here, window)?;
            match here.pc.close_tab(window, Some(&full), &terms) {
                Ok(Closed::Missing) if looks > 0 => {}
                came => break closed_told(came, name).into(),
            }
        },
        Web::Tab(tab) => loop {
            looks -= 1;
            let (window, full) = match find(here, &windows, tab, false)? {
                Found::One(window, full) => (window, full),
                // It is opened then: that is what they want to see.
                Found::Missing => return instead(here, Some(name), tab),
                found => break found_told(found, name),
            };
            come(here, window)?;
            match here.pc.tab(window, &To::Named(full.clone()), &terms) {
                Ok(Tab::Missing) if looks > 0 => {}
                Ok(Tab::Missing) => break missing(&short(&full)).into(),
                Ok(Tab::Already(tab)) => break tab_told(Tab::Chosen(tab), name),
                Ok(came) => break tab_told(came, name),
                Err(why) => break super::work::no(why).into(),
            }
        },
        Web::NextTab | Web::PreviousTab => {
            come(here, window)?;
            let to = match what {
                Web::NextTab => To::Next,
                _ => To::Previous,
            };
            match here.pc.tab(window, &to, &terms) {
                Ok(came) => tab_told(came, name),
                Err(why) => super::work::no(why).into(),
            }
        }
        Web::Back => {
            come(here, window)?;
            let no = "There’s no page to go back to".into();
            told(steer(window, Steer::Back), "Went back a page", no)
        }
        Web::Forward => {
            come(here, window)?;
            let no = "There’s no page to go forward to".into();
            told(steer(window, Steer::Forward), "Went forward a page", no)
        }
        Web::Reload => {
            come(here, window)?;
            let no = format!("{name} didn’t reload the page");
            told(steer(window, Steer::Reload), "Reloaded the page", no)
        }
        Web::Show | Web::Open(_) | Web::Search { .. } | Web::WhichTab => {
            unreachable!("done before")
        }
    })
}
/// The tab that somebody means, in all windows of a browser.
enum Found {
    /// In which window, and all of its name.
    One(Window, String),
    Several(Vec<String>),
    /// More than one with the same name, where it has to be one.
    Alike(String),
    Missing,
    /// The browser shows no tabs.
    Hidden,
}
/// `closes`: it is to go, and so it has to be the only one that is meant.
fn find(here: &Here, windows: &[Window], words: &str, closes: bool) -> Result<Found, Not> {
    let terms = here.terms();
    let mut all: Vec<(Window, String)> = vec![];
    let (mut refused, mut sealed, mut hidden) = (None, false, false);
    let mut asleep = vec![];
    for window in windows.iter().take(WINDOWS) {
        if here.stop.stopped() {
            return Err(Outcome::Stopped.into());
        }
        match here.pc.tabs(*window, &terms) {
            Ok(names) if names.is_empty() => hidden = true,
            Ok(names) => all.extend(names.into_iter().map(|n| (*window, n))),
            Err(Why::Asleep) => asleep.push(*window),
            // Nothing is looked for in a private one.
            Err(Why::Sealed) => sealed = true,
            Err(why) => refused = refused.or(Some(why)),
        }
    }
    let among = |all: &[(Window, String)]| {
        let names: Vec<&str> = all.iter().map(|(_, n)| n.as_str()).collect();
        meant(&names, words, !closes)
    };
    let mut found = among(&all);
    // One that is minimized and was never read can be read once it is seen.
    for window in asleep {
        if !found.is_empty() {
            break;
        }
        come(here, window)?;
        match here.pc.tabs(window, &terms) {
            Ok(names) => {
                all.extend(names.into_iter().map(|n| (window, n)));
                found = among(&all)
            }
            Err(why) => refused = refused.or(Some(why)),
        }
    }
    let one = |at: usize| Found::One(all[at].0, all[at].1.clone());
    let mut names: Vec<String> = vec![];
    for at in &found {
        let name = short(&all[*at].1);
        if !names.contains(&name) {
            names.push(name)
        }
    }
    let refused = refused.or((sealed && all.is_empty() && !hidden).then_some(Why::Sealed));
    Ok(match (found.as_slice(), refused) {
        ([], Some(why)) => return Err(super::work::no(why).into()),
        ([], None) if hidden => Found::Hidden,
        ([], None) => Found::Missing,
        ([at], _) => one(*at),
        // To look at, one is as good as the other.
        ([at, ..], _) if names.len() == 1 && !closes => one(*at),
        _ if names.len() == 1 => Found::Alike(names.remove(0)),
        _ => {
            names.truncate(5);
            Found::Several(names)
        }
    })
}
fn found_told(found: Found, browser: &str) -> Worked {
    match found {
        Found::Several(answers) => Outcome::Which {
            asks: "Which tab?".into(),
            answers,
        },
        Found::Alike(name) => alike(&name),
        Found::Hidden => hidden(browser),
        Found::Missing | Found::One(..) => unreachable!("told by whoever looked for it"),
    }
    .into()
}
fn alike(name: &str) -> Outcome {
    not(&format!(
        "More than one tab is called {}, so nothing was closed. Click the one you mean, then say “close this tab”",
        quoted(name)
    ))
}
fn hidden(browser: &str) -> Outcome {
    not(&format!(
        "Couldn’t see any tabs in {browser}. Leave full screen and try again"
    ))
}
fn asks_first(browser: &str) -> Outcome {
    not(&format!(
        "{browser} is asking you something first. Answer it there"
    ))
}
fn closed_told(came: Result<Closed, Why>, browser: &str) -> Outcome {
    match came {
        Ok(Closed::Gone(name)) => done(format!("Closed {}", quoted(&name))),
        Ok(Closed::Asks(Some(name))) => not(&format!(
            "{} is still open. {browser} is asking whether to leave. Answer it there",
            quoted(&name)
        )),
        Ok(Closed::Asks(None)) => asks_first(browser),
        Ok(Closed::Many) => not("Several tabs are selected, so nothing was closed. \
             Click the one you mean and try again"),
        Ok(Closed::Kept(name)) => not(&format!(
            "Couldn’t switch to {}, so nothing was closed",
            quoted(&name)
        )),
        Ok(Closed::Alike(name)) => alike(&name),
        Ok(Closed::Unseen(name)) => {
            unseen(format!("Couldn’t confirm that {} closed", quoted(&name)))
        }
        Ok(Closed::Missing | Closed::Not) => not(&format!("{browser} didn’t close the tab")),
        Ok(Closed::Stopped) => Outcome::Stopped,
        Err(why) => super::work::no(why),
    }
}
fn tab_told(came: Tab, browser: &str) -> Worked {
    match came {
        Tab::Chosen(name) => done(format!("Switched to {}", quoted(&name))),
        Tab::Already(name) => already(&format!("{} is already the current tab", quoted(&name))),
        Tab::Missing => not("There’s no other tab"),
        Tab::Hidden => hidden(browser),
        Tab::Unseen(name) => unseen(format!("Couldn’t confirm switching to {}", quoted(&name))),
        Tab::Stopped => Outcome::Stopped,
    }
    .into()
}
