//! What people ask of a browser: "open up a YouTube tab and search for lofi,
//! and pull it up in my Vivaldi browser". Where it is to happen, the site and
//! the words to look for come in any order, so each is taken off the request
//! until only one thing is left to do. Whatever is left over beside that makes
//! it a request for the model, as everywhere here.
use super::*;
use crate::desktop::app_key;

#[cfg(test)]
mod tests;

/// Where it is to happen, as far as the words say it.
#[derive(Clone, Debug, Default)]
struct Where {
    /// A browser that is on this PC, by its name.
    browser: Option<String>,
    /// They spoke of a tab.
    tab: bool,
    /// They spoke of a browser or of a tab at all.
    said: bool,
}
impl Where {
    fn and(self, other: Self) -> Self {
        Self {
            browser: self.browser.or(other.browser),
            tab: self.tab || other.tab,
            said: self.said || other.said,
        }
    }
}
fn web(at: &Where, what: Web) -> Act {
    Act::Web {
        browser: at.browser.clone(),
        what,
    }
}

/// Whether an app of this PC is a browser.
pub fn is_one(name: &str, apps: &Apps) -> bool {
    let found = apps::one(apps.entries(), name).ok().flatten();
    found.is_some_and(|all| {
        all.iter()
            .any(|a| platform_win::hands::is_browser(&apps::effective_exe_stem(a)))
    })
}
fn is_browser(name: &str, cx: &Context) -> bool {
    is_one(name, cx.apps)
}
/// "My current Vivaldi browser that's open", "a new tab in Chrome": every word
/// of it says which window is meant.
fn place(p: Part, cx: &Context) -> Option<Where> {
    const WORDS: &[&str] = &[
        "a",
        "an",
        "the",
        "my",
        "this",
        "that",
        "that's",
        "which",
        "is",
        "i",
        "have",
        "already",
        "currently",
        "current",
        "open",
        "opened",
        "active",
        "existing",
        "running",
        "new",
        "another",
        "separate",
        "different",
        "fresh",
        "blank",
        "empty",
        "own",
        "in",
        "of",
        "on",
        "web",
        "internet",
        "window",
        "right",
        "now",
        "up",
    ];
    let mut at = Where::default();
    let mut rest = p;
    while !rest.words.is_empty() {
        let named = (1..=rest.words.len().min(3)).rev().find_map(|n| {
            let name = rest.to(n);
            let known = !name.is(PRONOUNS) && !name.has(&["browser"]);
            let app = known.then(|| app(name, Among::Exactly, cx)).flatten()?;
            is_browser(&app, cx).then_some((n, app))
        });
        let n = match named {
            Some((n, app)) => {
                if at.browser.replace(app).is_some() {
                    return None;
                }
                at.said = true;
                n
            }
            None if rest.to(1).is(&["tab"]) => {
                (at.tab, at.said) = (true, true);
                1
            }
            None if rest.to(1).is(&["browser"]) => {
                at.said = true;
                1
            }
            None if rest.to(1).has(WORDS) => 1,
            None => return None,
        };
        rest = rest.from(n)
    }
    at.said.then_some(at)
}

/// What people say when the first result is to be opened as well.
const FIRST: &[&str] = &[
    "pull it up",
    "pull that up",
    "pull one up",
    "pull up one",
    "bring it up",
    "bring one up",
    "play it",
    "play that",
    "play one",
    "play me one",
    "start it",
    "start playing it",
    "watch it",
    "put it on",
    "put one on",
    "open it up",
    "open it",
    "open one",
    "load it up",
];
/// The same with a verb and what it is about.
const PICKS: &[&str] = &[
    "pull up", "bring up", "play me", "play", "open up", "open", "watch", "put on", "start",
    "load up", "click on", "click", "select", "choose", "pick", "go to",
];
const PICKED: &[&str] = &[
    "the first one",
    "the first video",
    "the first result",
    "the first link",
    "the first thing",
    "the first one that comes up",
    "the first video that comes up",
    "the first result that comes up",
    "the top one",
    "the top video",
    "the top result",
    "the video",
];
/// And what they say when they want to see all of them.
const ALL_OF_THEM: &[&str] = &[
    "show me",
    "show me the results",
    "show me the videos",
    "show me what comes up",
    "show me what you find",
    "show me what there is",
    "show them to me",
    "pull up the results",
    "pull them up",
    "pull up the videos",
    "open the results",
    "bring them up",
];
fn picks(p: Part) -> bool {
    p.is(FIRST) || p.after(PICKS).is_some_and(|what| what.is(PICKED))
}

/// A request without what stands round the thing itself.
struct Bare<'a> {
    p: Part<'a>,
    at: Where,
    first: bool,
}
/// Takes off the end where it is to happen, and what is to be done with what
/// was found.
fn bare<'a>(p: Part<'a>, cx: &Context) -> Bare<'a> {
    let mut found = Bare {
        p,
        at: Where::default(),
        first: false,
    };
    // Each time something is taken off, and there is an end to that.
    loop {
        let p = found.p;
        if let Some(rest) = p.before(MANNERS) {
            found.p = rest;
            continue;
        }
        let links = ["in", "on", "using", "with", "inside", "through", "via"];
        let place = (1..p.words.len().saturating_sub(1)).find_map(|n| {
            let link = p.from(n).to(1).is(&links);
            let at = link.then(|| place(p.from(n + 1), cx)).flatten()?;
            Some((n, at))
        });
        if let Some((n, at)) = place {
            found.p = without_join(p.to(n));
            found.at = found.at.and(at);
            continue;
        }
        let after = joints_of(p).into_iter().rev().find_map(|(end, next)| {
            let tail = p.from(next);
            let tail = tail.after(&["then", "just", "please"]).unwrap_or(tail);
            let first = picks(tail);
            (first || tail.is(ALL_OF_THEM)).then_some((end, first))
        });
        if let Some((end, first)) = after {
            found.p = p.to(end);
            found.first |= first;
            continue;
        }
        return found;
    }
}
fn without_join(mut p: Part) -> Part {
    while let Some(rest) = p.before(&["and", "then"]) {
        p = rest
    }
    p
}
/// Where one thing ends and the next begins: behind a comma, and at an "and"
/// or a "then".
fn joints_of(p: Part) -> Vec<(usize, usize)> {
    let joins = |n: usize| p.from(n).to(1).is(&["and", "then", "plus", "afterwards"]);
    let mut all = vec![];
    let mut n = 1;
    while n < p.words.len() {
        let mut next = n;
        while next < p.words.len() && joins(next) {
            next += 1
        }
        let ends = next > n || p.cut_after(n);
        if next < p.words.len() && ends && !p.together(n - 1, next) {
            all.push((n, next))
        }
        n = next.max(n + 1)
    }
    all
}

/// The address of a site, by that or by its name, unless an app goes by it.
fn site(p: Part, cx: &Context) -> Option<String> {
    let p = p.after(&["the", "my"]).unwrap_or(p);
    let p = p
        .before(&["website", "site", "homepage", "home page", "app"])
        .unwrap_or(p);
    if app(p, Among::Exactly, cx).is_some() {
        return None;
    }
    let said = p.said();
    links::title(&said).and_then(|_| links::named(&said))
}
/// A site in a place: "a new YouTube tab", "YouTube in my browser", or one of
/// the two alone.
fn spot(p: Part, cx: &Context) -> Option<(Where, Option<String>)> {
    if let Some(at) = place(p, cx) {
        return Some((at, None));
    }
    let Bare { p, at, first } = bare(p, cx);
    if first {
        return None;
    }
    if let Some(name) = site(p, cx) {
        return Some((at, Some(name)));
    }
    let new = ["a new", "another", "a", "an", "new", "the", "my", "one"];
    let tab = Where {
        tab: true,
        said: true,
        ..Default::default()
    };
    // "A new tab with YouTube", and "a new YouTube tab".
    let p = p.after(&new).unwrap_or(p);
    let name = match p.after(&["tab with", "tab for", "tab to", "tab of", "tab on"]) {
        Some(name) => site(name, cx),
        None => site(p.before(&["browser tab", "tab"])?, cx),
    };
    Some((at.and(tab), Some(name?)))
}

/// What leads to a site or into a browser.
const GO: &[&str] = &[
    "open me up",
    "open up",
    "open",
    "go over to",
    "go onto",
    "go into",
    "go to",
    "go on",
    "head over to",
    "head to",
    "hop on",
    "hop onto",
    "get on",
    "jump on",
    "jump onto",
    "jump to",
    "navigate to",
    "visit",
    "pull up",
    "bring up",
    "launch",
    "start up",
    "start",
    "switch over to",
    "switch to",
    "load up",
    "load",
    "take me to",
    "use",
    "create",
    "make",
    "in",
    "on",
];
/// What looks for something.
const SEEK: &[&str] = &[
    "do a search for",
    "run a search for",
    "search up",
    "search for",
    "search",
    "look up",
    "look for",
    "find me",
    "find",
    "type in",
];
/// What wants to have it started.
const PLAY: &[&str] = &[
    "play me",
    "play",
    "watch",
    "put on",
    "throw on",
    "start playing",
];
/// And what wants it on the screen, where one video is meant.
const SHOW: &[&str] = &[
    "pull up", "bring up", "open up", "open", "load up", "get me", "show me", "show", "give me",
];

/// All that is asked for, where it begins with something for a browser.
pub fn acts(whole: Part, cx: &Context) -> Option<Vec<Act>> {
    // Nobody says more than this at once, and each part is read several times.
    const LONG: usize = 60;
    const PARTS: usize = 4;
    if whole.words.len() > LONG {
        return None;
    }
    let all = act(whole, cx);
    let seeks = |act: &Act| {
        matches!(
            act,
            Act::Web {
                what: Web::Search { .. },
                ..
            }
        )
    };
    // The words of a search run to its end, unless something else is asked for
    // from an "and" on. "How to open and close a door" is one thing.
    let joints = joints_of(whole);
    let how = whole.has(&["how", "what", "why", "when", "where"]);
    if joints.len() <= PARTS && !how {
        for (end, next) in joints {
            let rest = whole.from(next);
            // "And play the first one" belongs to what stands before it.
            let to = joints_of(rest).first().map_or(rest.words.len(), |j| j.0);
            if rest.words.len() < 2 || picks(rest.to(to)) || rest.to(to).is(ALL_OF_THEM) {
                continue;
            }
            // Of "open a YouTube tab and search it" the first half is no
            // request of its own.
            let Some(first) = act(whole.to(end), cx).filter(|a| all.is_none() || seeks(a)) else {
                continue;
            };
            let last = Last::of(&first);
            let here = Context {
                last: Some(&last),
                ..*cx
            };
            if let Some(more) = orders_of(rest, &here) {
                return Some([vec![first], more].concat());
            }
        }
    }
    all.map(|act| vec![act])
}
/// One thing for a browser, with every word spoken for.
pub fn act(whole: Part, cx: &Context) -> Option<Act> {
    let whole = peeled(whole)?;
    let front = cx.front.is_some_and(|app| is_browser(app, cx));
    if let Some(act) = tabs(whole, front, cx) {
        return Some(act);
    }
    let Bare {
        mut p,
        mut at,
        first,
    } = bare(whole, cx);
    // "Open Vivaldi, go to YouTube and …"
    let mut on: Option<String> = None;
    let mut led = false;
    for _ in 0..4 {
        let Some((place, name, rest)) = head(p, cx) else {
            break;
        };
        at = at.and(place);
        on = name.or(on);
        led = true;
        p = peeled(rest)?
    }
    if let Some((text, name, plays)) = seeks(p, on.as_deref(), &at, led, cx) {
        let on = name.or(on);
        // Of a site that cannot do it all results are shown, and it is said.
        let first = first || plays;
        return Some(web(
            &at,
            Web::Search {
                site: on.as_deref().and_then(links::title),
                text,
                first,
            },
        ));
    }
    if first {
        return None;
    }
    // Nothing to look for: it is the place itself that is wanted.
    let (place, name) = spot(p.after(GO)?, cx)?;
    let at = at.and(place);
    match name.or(on) {
        // Without a word about where, the site is one like any other.
        Some(_) if !at.said => None,
        Some(address) => Some(web(&at, Web::Open(address))),
        None if at.tab => {
            let theirs = at.browser.is_none() && !p.has(&["browser"]) && tab_of_front(cx);
            (!theirs).then(|| web(&at, Web::NewTab))
        }
        None if at.browser.is_none() => Some(web(&at, Web::Show)),
        // "Open Chrome" is an app like any other.
        None => None,
    }
}
/// "Open a YouTube tab and …", "on YouTube, …": where it is, and the rest.
fn head<'a>(p: Part<'a>, cx: &Context) -> Option<(Where, Option<String>, Part<'a>)> {
    let to = p.after(GO)?;
    let split = joints_of(to)
        .into_iter()
        .find_map(|(end, next)| Some((spot(to.to(end), cx)?, to.from(next))));
    // A microphone writes no commas: "go to YouTube search for lofi".
    let split = split.or_else(|| {
        (1..to.words.len().min(7)).rev().find_map(|n| {
            let rest = to.from(n);
            let begins = rest.after(SEEK).or(rest.after(PLAY)).is_some();
            begins.then(|| Some((spot(to.to(n), cx)?, rest))).flatten()
        })
    });
    let ((at, name), rest) = split?;
    Some((at, name, rest))
}

/// What is looked for, the site it is looked for on, and whether the first
/// result is wanted: "search YouTube for lofi", "play lofi on YouTube", "a
/// YouTube video about lofi". `led` is where a site or a browser was opened
/// for it just before.
fn seeks(
    p: Part,
    on: Option<&str>,
    at: &Where,
    led: bool,
    cx: &Context,
) -> Option<(String, Option<String>, bool)> {
    if let Some(what) = p.after(&["google for", "google"]) {
        // "Google the weather" wants to know it, and is answered.
        let another = ["maps", "docs", "drive", "calendar", "news", "images"];
        let text = text(what)?;
        let shown = (led || at.said) && !what.to(1).is(&another);
        return shown.then_some((text, links::named("google"), false));
    }
    // "Search YouTube for lofi", "look on Amazon for a lamp".
    if let Some(what) = p.after(&["search on", "search in", "search", "look on", "check"]) {
        if let Some((name, what)) = what.parted_first(&["for"]) {
            if let Some(name) = site(name, cx) {
                return Some((text(what)?, Some(name), false));
            }
        }
    }
    let (seek, play, show) = (p.after(SEEK), p.after(PLAY), p.after(SHOW));
    let what = seek.or(play).or(show)?;
    // "Play the next video" is for whatever plays.
    let next = what.after(&["the next", "the previous", "the last"]);
    if next.is_some() || media_key(what).is_some() || media_key(p).is_some() {
        return None;
    }
    let (text, name) = named_site(what, cx).or_else(|| Some((text(what)?, None)))?;
    let here = name.as_deref().or(on);
    if here.is_none() {
        // "Find lofi in Chrome" is for the Find bar of its window, and "find
        // me the cheapest flight" wants to be answered.
        let looks = p.after(&["find me", "find", "look for"]).is_none();
        return (seek.is_some() && looks && (led || at.said)).then_some((text, None, false));
    }
    if seek.is_some() {
        return Some((text, name, false));
    }
    // To open or to play something on a site is known of videos alone.
    let one = !many(what);
    let first = play.is_some() || p.after(&["show me", "show"]).is_none() && one;
    here.is_some_and(links::opens_first)
        .then_some((text, name, first))
}
/// Whether more than one is asked for, as in "funny cat videos".
fn many(what: Part) -> bool {
    what.has(&["videos", "clips", "tutorials", "results", "trailers"])
}
/// What a video is called, and what leads to what it is about.
const VIDEO: &[&str] = &["video", "videos", "clip", "clips"];
const ABOUT: &[&str] = &[
    "about",
    "on",
    "of",
    "for",
    "called",
    "named",
    "titled",
    "showing",
    "that shows",
    "where",
    "with",
    "from",
    "by",
];
/// The words without the site they are looked for on: "lofi on YouTube", "a
/// YouTube video about lofi", "a video on YouTube about lofi".
fn named_site(what: Part, cx: &Context) -> Option<(String, Option<String>)> {
    if let Some((left, right)) = what.parted(&["on", "in", "from", "at"]) {
        if let Some(name) = site(right, cx) {
            return Some((text(left)?, Some(name)));
        }
    }
    for n in 0..what.words.len() {
        for len in (1..=2.min(what.words.len() - n)).rev() {
            let (left, name, right) = (what.to(n), what.from(n).to(len), what.from(n + len));
            // A name in the middle is one only where a video stands beside it.
            let on = n > 1 && left.before(&["on", "from"]).is_some();
            let left = left.before(&["on", "from"]).unwrap_or(left);
            let beside = !right.words.is_empty() && right.to(1).has(VIDEO)
                || on && left.from(left.words.len() - 1).has(VIDEO);
            if !beside {
                continue;
            }
            let Some(name) = site(name, cx) else {
                continue;
            };
            let words = [left.words, right.words].concat();
            return Some((text(Part::new(what.text, &words))?, Some(name)));
        }
    }
    None
}
/// The words to look for: without "a video about", and never a word that only
/// points at something.
fn text(p: Part) -> Option<String> {
    const LEADS: &[&str] = &["a", "an", "the", "some", "any", "me", "one"];
    const NOTHING: &[&str] = &[
        "it",
        "this",
        "that",
        "them",
        "these",
        "those",
        "something",
        "anything",
        "stuff",
        "things",
        "one",
        "more",
        "video",
        "videos",
        "clip",
        "clips",
        "music",
        "tab",
        "page",
    ];
    let mut bare = p;
    while let Some(rest) = bare.after(LEADS) {
        bare = rest
    }
    let about = bare.after(VIDEO).and_then(|rest| rest.after(ABOUT));
    let p = about.unwrap_or(if bare.is(NOTHING) { return None } else { p });
    let said = p.said();
    let said = said.trim_matches(|c: char| c.is_whitespace() || "\"“”„'‘’".contains(c));
    (said.chars().any(char::is_alphanumeric) && said.chars().count() <= 200)
        .then(|| said.to_owned())
}

/// Programs that have tabs of their own, or a new one of something.
const WITH_TABS: &[&str] = &[
    "notepad",
    "notepad++",
    "windowsterminal",
    "terminal",
    "fileexplorer",
    "explorer",
    "visualstudiocode",
    "vscode",
    "cursor",
    "zed",
    "sublimetext",
    "obsidian",
    "excel",
];
/// Whether "a new tab" may be one of the program in front.
fn tab_of_front(cx: &Context) -> bool {
    let has = |app: &str| WITH_TABS.contains(&app_key(app).as_str());
    cx.front.is_some_and(has)
}
/// Words of a tab that say no more than which one is in sight.
const THIS_ONE: &[&str] = &[
    "this", "the", "that", "my", "current", "browser", "open", "active", "tab",
];
/// Words that say which tab by its place or its age, or whose it is, and not
/// by its name.
const WHICH: &[&str] = &[
    "new", "newest", "old", "oldest", "next", "previous", "other", "others", "first", "second",
    "third", "last", "latest", "left", "right", "middle", "empty", "blank", "same", "whole", "a",
    "an", "another", "any", "one", "all", "every", "it", "me", "now", "us", "please",
];
/// What is done with a tab, and with the page in it. Other programs have both
/// as well: without a word about where, it is meant of a browser in `front`,
/// and no tab is closed that the person does not see.
fn tabs(p: Part, front: bool, cx: &Context) -> Option<Act> {
    // "Close this tab in Chrome": all but that is the order itself.
    let mut at = Where::default();
    let mut p = p;
    if let Some((left, right)) = p.parted(&["in", "on"]) {
        if let Some(place) = place(right, cx).filter(|w| !w.tab) {
            (p, at) = (left, place)
        }
    }
    let front = front || at.said;
    // "The library tab" is one of Steam, and "the YouTube tab" of no app.
    // In "Vivaldi's current tab" the name says where, and that is for a model.
    let where_it_is = |w: &Word| is_browser(w.key.trim_end_matches("'s"), cx);
    let known = |name: Part| {
        (front || site(name, cx).is_some())
            && !(name.words.len() > 1 && name.words.iter().any(where_it_is))
    };
    let this_one = |name: Part| name.words.iter().all(|w| THIS_ONE.contains(&&*w.key));
    let what = tab_work(p, front, known, this_one).or_else(|| page_work(p).filter(|_| front))?;
    (what != Web::NewTab || at.said || !tab_of_front(cx)).then(|| web(&at, what))
}
fn tab_work(
    p: Part,
    front: bool,
    known: impl Fn(Part) -> bool,
    this_one: impl Fn(Part) -> bool,
) -> Option<Web> {
    if p.is(&[
        "new tab",
        "open new tab",
        "open tab",
        "open a tab",
        "add a tab",
        "add a new tab",
        "give me a new tab",
    ]) {
        return Some(Web::NewTab);
    }
    let closes = p.after(&[
        "close out of",
        "close out",
        "close",
        "exit out of",
        "exit",
        "get rid of",
        "kill",
    ]);
    if let Some(what) = closes {
        if what.has(&["tab"]) && this_one(what) {
            return front.then_some(Web::CloseTab(None));
        }
        let name = tab_called(what).filter(|name| known(*name))?;
        // "The last tab" is called something else.
        let place = |w: &Word| WHICH.contains(&&*w.key) || THIS_ONE.contains(&&*w.key);
        return (!name.words.iter().all(place)).then(|| Web::CloseTab(Some(name.said())));
    }
    let to = p.after(&[
        "switch back to",
        "switch over to",
        "switch to",
        "go back to",
        "go over to",
        "go to",
        "change to",
        "jump to",
        "move to",
        "flip to",
        "take me back to",
        "take me to",
        "show me",
        "bring up",
    ]);
    let bare = to.unwrap_or(p);
    let bare = bare.after(&["the", "my"]).unwrap_or(bare);
    if front {
        let next = ["next tab", "tab after this", "tab to the right"];
        let before = [
            "previous tab",
            "tab before",
            "tab before this",
            "tab to the left",
        ];
        if bare.is(&next) || p.is(&["switch tabs", "change tabs"]) {
            return Some(Web::NextTab);
        }
        if bare.is(&before) {
            return Some(Web::PreviousTab);
        }
    }
    // "Open a YouTube tab" wants a new one, and "the YouTube tab" the one
    // there is.
    let to = to.or_else(|| {
        let what = p.after(&["open up", "open", "pull up"])?;
        what.after(&["the", "my"]).map(|_| what)
    });
    let name = tab_called(to?)?;
    let which = [
        "new", "next", "previous", "other", "first", "last", "second", "third", "a", "another",
    ];
    (known(name) && !this_one(name) && !name.has(&which)).then(|| Web::Tab(name.said()))
}
/// What is done to the page in sight.
fn page_work(p: Part) -> Option<Web> {
    if p.is(&[
        "go back a page",
        "go back one page",
        "go back to the previous page",
        "go back to the last page",
        "go to the previous page",
        "back a page",
        "back one page",
        "previous page",
        "go back",
        "back",
    ]) {
        return Some(Web::Back);
    }
    if p.is(&[
        "go forward a page",
        "go forward one page",
        "forward a page",
        "go forward",
        "forward",
    ]) {
        return Some(Web::Forward);
    }
    let page = [
        "it", "page", "tab", "site", "website", "web page", "webpage",
    ];
    let again = p.after(&["refresh", "reload"]);
    let again = again.map(|what| what.after(&["this", "the", "my"]).unwrap_or(what));
    (p.is(&["refresh", "reload"]) || again.is_some_and(|what| what.is(&page)))
        .then_some(Web::Reload)
}
/// "The YouTube tab", "the tab with my mail": what it is called.
fn tab_called(p: Part) -> Option<Part> {
    let p = p.after(&["the", "my"]).unwrap_or(p);
    let behind = p.after(&[
        "tab that has",
        "tab that says",
        "tab called",
        "tab named",
        "tab with",
        "tab for",
    ]);
    let behind = behind.map(|name| name.after(&["the", "my"]).unwrap_or(name));
    behind.or_else(|| p.before(&["browser tab", "tab"]))
}

/// What goes on from the last act, where that was a search in a browser: its
/// first result, in the browser that it was done in, whatever is in front by
/// now.
pub fn follows(p: Part, last: &Last) -> Option<Act> {
    let Some(Act::Web { browser, what }) = &last.act else {
        return None;
    };
    let Web::Search { site, text, .. } = what else {
        return None;
    };
    picks(p).then(|| Act::Web {
        browser: browser.clone().or_else(|| last.app.clone()),
        what: Web::Search {
            site: site.clone(),
            text: text.clone(),
            first: true,
        },
    })
}
/// What "close it" and "quit this" end where a browser is meant and nobody has
/// said its name, or that it is the window: one tab, and never all of them.
/// `app` is what "it" was found to be, and nothing where that is in front.
pub fn one_tab(what: Part, app: Option<&str>, cx: &Context) -> Option<Act> {
    let this = what.is(&["this"]);
    if !this && !what.is(PRONOUNS) || what.has(&["app"]) {
        return None;
    }
    let front = cx.front.filter(|f| is_browser(f, cx));
    let last = cx.last.and_then(|l| l.act.as_ref()).filter(|_| !this);
    let Some(Act::Web { what: last, .. }) = last else {
        // "Open Chrome", "close it" is said of all of it.
        return (app.is_none() && front.is_some())
            .then(|| web(&Where::default(), Web::CloseTab(None)));
    };
    // By the name of the last act, for they may have gone on to another tab.
    let name = match last {
        Web::Open(to) | Web::Search { site: Some(to), .. } => links::title(to),
        Web::Search { text, .. } => Some(text.clone()),
        Web::Tab(name) => Some(name.clone()),
        _ => None,
    };
    let there = front.is_some_and(|f| app.is_none_or(|a| app_key(f) == app_key(a)));
    Some(Act::Web {
        browser: app.map(str::to_owned),
        what: match name {
            Some(name) => Web::CloseTab(Some(name)),
            None if there => Web::CloseTab(None),
            None => Web::WhichTab,
        },
    })
}
