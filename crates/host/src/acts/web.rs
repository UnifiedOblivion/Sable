//! Something in a browser: a page or a search in a tab of its own, the first
//! result of that, and the tabs that are open. The browser is the one that was
//! named, or else the one in front, or else the one Windows opens links with.
use super::{already, done, not, pc::*, players::barred, unseen, work::*};
use platform_win::{
    discovery::Application,
    hands::{
        browser::{First, Steer, Tab, To},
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
    let before = here.pc.front();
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
    let there = here.until(OPENS, LOOK, || here.pc.front() != before)?;
    let now = here.pc.front().window;
    let Some(browser) = browser else {
        let window = there.then_some(now);
        return Ok(Opened { there, window });
    };
    let windows = || {
        let mut all = here.known().entries().to_vec();
        here.pc.windows(&mut all);
        windows_by(&all, &browser.app)
    };
    // It may be starting.
    here.until(STARTS, LOOK * 4, || !windows().is_empty())?;
    let windows = windows();
    let window = windows.iter().find(|w| **w == now).or(windows.first());
    if let Some(window) = window {
        come(here, *window)?
    }
    Ok(Opened {
        there: there || window.is_some_and(|w| here.pc.front().window == *w && *w != before.window),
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
        what => {
            let Some(browser) = browser(here, said, true)? else {
                // A tab of a site can still be opened where nothing is.
                return match what {
                    Web::Tab(name) => instead(here, None, name),
                    _ => none(),
                };
            };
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
            let says = format!("{shown}, but Sable can’t pick a result there yet");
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
            Err(_) => unseen(format!("{shown}, but couldn’t open the first result")),
        }
        .into(),
    ))
}

/// Where no tab is called that: the site of that name in a new one.
fn instead(here: &Here, said: Option<&str>, name: &str) -> Result<Worked, Not> {
    match links::find(name) {
        Some(Link::Web(address)) => {
            let title = links::title(&address).unwrap_or(name.to_owned());
            page(here, said, &address, &title)
        }
        _ => Ok(not(&format!("No open tab is called {}", quoted(name))).into()),
    }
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
        return Ok(barred("work its tabs", name).into());
    }
    let terms = here.terms();
    let steer = |window, what| here.pc.steer(window, what, &terms);
    let told = |came: Result<bool, Why>, yes: &str, no: String| -> Worked {
        match came {
            Ok(true) => done(yes.into()),
            Ok(false) => not(&no),
            Err(why) => super::work::no(why),
        }
        .into()
    };
    Ok(match what {
        Web::NewTab => {
            come(here, window)?;
            let no = format!("{name} didn’t open a new tab");
            told(steer(window, Steer::NewTab), "Opened a new tab", no)
        }
        Web::CloseTab(None) => {
            let no = format!("{name} didn’t close the tab");
            told(steer(window, Steer::CloseTab), "Closed the tab", no)
        }
        Web::CloseTab(Some(tab)) => match find(here, &windows, tab)? {
            Ok((window, tab)) => {
                let yes = format!("Closed {}", quoted(&tab));
                let no = format!("{name} didn’t close the tab");
                told(steer(window, Steer::CloseTab), &yes, no)
            }
            Err(Tab::Missing) => not(&format!("No open tab is called {}", quoted(tab))).into(),
            Err(came) => tab_told(came),
        },
        Web::Tab(tab) => match find(here, &windows, tab)? {
            Ok((window, tab)) => {
                come(here, window)?;
                done(format!("Switched to {}", quoted(&tab))).into()
            }
            // It is opened then: that is what they want to see.
            Err(Tab::Missing) => return instead(here, Some(name), tab),
            Err(came) => tab_told(came),
        },
        Web::NextTab | Web::PreviousTab => {
            come(here, window)?;
            let to = match what {
                Web::NextTab => To::Next,
                _ => To::Previous,
            };
            match here.pc.tab(window, &to, &terms) {
                Ok(came) => tab_told(came),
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
        Web::Show | Web::Open(_) | Web::Search { .. } => unreachable!("done before"),
    })
}
/// Brings the tab of that name to the front of its window, wherever it is:
/// that window and the name, or what came of it where there is not one.
fn find(here: &Here, windows: &[Window], name: &str) -> Result<Result<(Window, String), Tab>, Not> {
    let to = To::Named(name.to_owned());
    let mut refused = None;
    for window in windows.iter().take(WINDOWS) {
        if here.stop.stopped() {
            return Err(Outcome::Stopped.into());
        }
        match here.pc.tab(*window, &to, &here.terms()) {
            Ok(Tab::Chosen(name) | Tab::Already(name)) => return Ok(Ok((*window, name))),
            Ok(Tab::Missing) => {}
            Ok(came) => return Ok(Err(came)),
            // One that is private or minimized says nothing of the others.
            Err(why) => refused = refused.or(Some(why)),
        }
    }
    match refused {
        Some(why) => Err(super::work::no(why).into()),
        None => Ok(Err(Tab::Missing)),
    }
}
fn tab_told(came: Tab) -> Worked {
    match came {
        Tab::Chosen(name) => done(format!("Switched to {}", quoted(&name))),
        Tab::Already(name) => already(&format!("{} is the open tab", quoted(&name))),
        Tab::Several(answers) => Outcome::Which {
            asks: "Which tab?".into(),
            answers,
        },
        Tab::Missing => not("There’s no other tab"),
        Tab::Unseen(name) => unseen(format!("Couldn’t confirm that {} came up", quoted(&name))),
        Tab::Stopped => Outcome::Stopped,
    }
    .into()
}
