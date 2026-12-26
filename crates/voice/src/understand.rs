//! From what a person said to what Sable does, on this PC and without a model.
//!
//! One reader for everything it knows. Every word of a request has to be
//! spoken for: by a verb, a name this PC knows, a figure, or as a word that
//! says nothing. What is left over makes it a request for the model. So
//! "turn down his offer politely" is no volume, and "open ended questions"
//! opens nothing. It never guesses, and of several things in one sentence it
//! knows all or none.
//!
//! Only the person's own words come in here, those of a follow-up too. Never
//! a model's reply, the screen, the clipboard or what an app says. "It" is
//! what the last act was about, and nothing from an answer.
use crate::{
    acts::*,
    apps::{self, Among, Apps, Found},
    desktop::current_window,
    links, spoken_settings,
    task::{self, frame::Reader},
};
use platform_win::{preferences::Preferences, tune};

mod browser;
mod part;
mod sound;
pub(crate) use browser::is_one as is_browser;
use part::{percent, tokens, Part, Word};

/// What the words are held against.
pub struct Context<'a> {
    pub apps: &'a Apps,
    pub prefs: &'a Preferences,
    /// The app in front when Ask began, by its name.
    pub front: Option<&'a str>,
    pub last: Option<&'a Last>,
}
/// The last act, for "it", "louder" and "the other one".
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Last {
    pub act: Option<Act>,
    /// The app it was about.
    pub app: Option<String>,
    /// What else would have fitted, where the person was asked which.
    pub others: Vec<String>,
    /// What was left undone when the person took the keyboard.
    pub rest: Option<Act>,
}
impl Last {
    pub fn of(act: &Act) -> Self {
        Self {
            act: Some(act.clone()),
            app: task::app_of(act).map(str::to_owned),
            others: vec![],
            rest: None,
        }
    }
}

/// More than this is a letter and no request.
const LONGEST: usize = 400;
/// Whoever wants more than this at once is asked how, by the model.
const MOST: usize = 6;

/// The acts a request asks for, in the order they were said. `None` where
/// anything in it is not known, and then nothing of it is done here.
pub fn understand(said: &str, cx: &Context) -> Option<Vec<Act>> {
    // What is too long for a model to act on is too long for this as well.
    let long = said.len() > task::frame::LONGEST;
    if long || said.contains([';', '\n', '\r']) || !cx.prefs.desktop_actions {
        return None;
    }
    let words = tokens(said);
    let whole = Part::new(said, &words);
    if words.is_empty() || words.len() > LONGEST {
        return None;
    }
    if whole.asks() {
        return question(whole).map(|act| vec![act]);
    }
    let called = addressed(whole);
    // Text in quotes is what to write or to look for, and orders nothing.
    if peeled(called).unwrap_or(called).quoted() {
        return None;
    }
    if called
        .after(&["don't", "dont", "do not", "never"])
        .is_some()
    {
        // "Don't let my PC fall asleep" is a setting. What else must not be
        // done is not done.
        return setting(called, cx).map(|act| vec![act]);
    }
    let acts = orders_of(called, cx)
        .or_else(|| as_well(called, peeled(whole)?, cx).map(|act| vec![act]))
        .or_else(|| unknown(called, peeled(whole)?).map(|act| vec![act]))?;
    // "Close Steam, actually Discord" takes something back, and which of the
    // two is meant is for a model. A title or a note may well say "no".
    let quotes = |act: &Act| {
        matches!(
            act,
            Act::Note { .. } | Act::Remind { .. } | Act::Find { .. } | Act::Link { .. }
        ) || matches!(
            act,
            Act::Music { .. } | Act::Photos { .. } | Act::Songs { .. } | Act::Web { .. }
        )
    };
    // "Open Vivaldi and close this tab": the one in front now, or the one that
    // comes to the front with it. No tab is brought back.
    let opened = acts
        .iter()
        .position(|a| matches!(a, Act::Open { app } if is_browser(app, cx.apps)));
    let closes = |a: &Act| {
        let what = Web::CloseTab(None);
        matches!(a, Act::Web { browser: None, what: w } if *w == what)
    };
    if opened.is_some_and(|n| acts[n..].iter().any(closes)) {
        return None;
    }
    (!turns(called) || called.is(OTHER) || acts.iter().all(quotes)).then_some(acts)
}
/// Whether they change their mind on the way.
fn turns(p: Part) -> bool {
    turn(p).is_some()
}
/// The word at which they do.
fn turn(p: Part) -> Option<usize> {
    const BACK: &[&str] = &[
        "no", "nope", "actually", "sorry", "wait", "scratch", "kidding", "mean", "meant",
    ];
    (1..p.words.len()).find(|n| p.from(*n).to(1).has(BACK))
}
/// What is ordered in a stretch of a request that only orders.
fn orders_of(called: Part, cx: &Context) -> Option<Vec<Act>> {
    let whole = peeled(called).filter(|p| !p.quoted())?;
    // What is kept or taken from the last act may speak of a site as well.
    let kept = kept(whole).or_else(|| follows(whole, cx)).is_some();
    if let Some(acts) = (!kept).then(|| browser::acts(whole, cx)).flatten() {
        return Some(acts);
    }
    if let Some(act) = one(whole, cx) {
        return Some(vec![act]);
    }
    if let Some(name) = whole.after(&["restart", "relaunch", "reopen"]) {
        let name = name.before(&["again"]).unwrap_or(name);
        if let Some(app) = app(name, Among::Running, cx) {
            let quit = cx.apps.runs(&app).then(|| Act::Quit {
                app: Some(app.clone()),
                force: false,
            });
            // "It" may have been quit a moment ago.
            if quit.is_some() || name.is(PRONOUNS) {
                return Some(quit.into_iter().chain([Act::Open { app }]).collect());
            }
        }
    }
    several(whole, cx)
}

/// What the words order without a model, for a request that a model works on.
#[derive(Clone, Debug, Default)]
pub struct Orders {
    acts: Vec<Act>,
    /// Every word is spoken for: what is not among the acts was not ordered.
    all: bool,
    /// They took back something it knows.
    turned: bool,
    /// The numbers in the words.
    numbers: Vec<u64>,
}
/// Reads a request part by part. What only wants to know something may stand
/// beside what orders something: "read Discord and quit Steam".
pub fn orders(said: &str, cx: &Context) -> Orders {
    const QUOTES: [char; 12] = [
        '"', '“', '”', '„', '«', '»', '‘', '「', '『', '《', '‹', '`',
    ];
    let mut found = Orders::default();
    let long = said.len() > task::frame::LONGEST;
    if long || said.contains([';', '\n', '\r']) || said.contains(QUOTES) {
        return found;
    }
    // "'Quit Steam' or something" is what somebody said.
    if said.starts_with('\'') || said.contains(" '") {
        return found;
    }
    let words = tokens(said);
    let whole = addressed(Part::new(said, &words));
    let parts = whole.parts();
    // Nothing that long is known to its last word.
    if words.is_empty() || words.len() > LONGEST / 4 || parts.len() > 2 * MOST {
        return found;
    }
    // Which half of a change of mind is meant is for a model to read.
    if let Some(at) = turn(whole) {
        let before = whole.to(at).parts();
        found.turned = before.last().is_some_and(|p| orders_of(p.1, cx).is_some());
        return found;
    }
    found.all = true;
    found.numbers = task::frame::numbers(said);
    let reads: Vec<bool> = parts.iter().map(|p| reads(p.1, cx)).collect();
    let named: Vec<Option<String>> = parts.iter().map(|p| names(p.1, cx)).collect();
    // "It" is the app that was named last before it.
    let orders = |run: Part, n: usize| {
        let near = named[..n].iter().flatten().next_back();
        let last = near.filter(|_| run.has(&["it", "that"])).map(|app| Last {
            app: Some(app.clone()),
            ..Default::default()
        });
        let last = last.as_ref().or(cx.last);
        orders_of(run, &Context { last, ..*cx })
    };
    let mut n = 0;
    while n < parts.len() {
        let to = (n..parts.len()).find(|k| reads[*k]).unwrap_or(parts.len());
        if to == n {
            n += 1;
            continue;
        }
        let run = whole.to(part_end(whole, parts[to - 1].1)).from(parts[n].0);
        if let Some(acts) = orders(run, n) {
            found.acts.extend(acts)
        } else {
            // Not all of it is known. What is still tells where a model turns
            // round what was said.
            found.all = false;
            for (k, part) in parts.iter().enumerate().take(to).skip(n) {
                found.acts.extend(orders(part.1, k).unwrap_or_default())
            }
        }
        n = to
    }
    found
}
/// The app that a part names last.
fn names(p: Part, cx: &Context) -> Option<String> {
    (0..p.words.len()).rev().find_map(|at| {
        let rest = p.from(at);
        (1..=rest.words.len().min(4))
            .rev()
            .filter(|n| !rest.to(*n).is(PRONOUNS))
            .find_map(|n| app(rest.to(n), Among::Exactly, cx))
    })
}
/// The place in `whole` where one of its parts ends.
fn part_end(whole: Part, part: Part) -> usize {
    let last = part.words.last();
    let at = |w: &Word| last.is_some_and(|l| std::ptr::eq(w, l));
    whole.words.iter().position(at).map_or(0, |n| n + 1)
}
/// Whether a part wants to have something read out and nothing else: "what
/// does Discord say", "read me the last message from Anna in Slack". Every
/// word has to be one that such a part has, the name of an app, or one name
/// behind a "from".
fn reads(p: Part, cx: &Context) -> bool {
    const VERBS: &[&str] = &[
        "read out",
        "read me",
        "read",
        "show me",
        "show",
        "tell me",
        "check",
        "look at",
        "look in",
        "look into",
        "what does",
        "what do",
        "what did",
        "what's",
        "what is",
        "whats",
        "who",
        "summarize",
    ];
    const WORDS: &[&str] = &[
        "the",
        "a",
        "my",
        "me",
        "last",
        "latest",
        "newest",
        "new",
        "first",
        "next",
        "unread",
        "recent",
        "message",
        "messages",
        "mail",
        "mails",
        "email",
        "emails",
        "chat",
        "chats",
        "channel",
        "post",
        "posts",
        "conversation",
        "in",
        "on",
        "from",
        "by",
        "of",
        "to",
        "what",
        "it",
        "is",
        "says",
        "say",
        "said",
        "wrote",
        "write",
        "there",
        "here",
        "window",
        "today",
        "aloud",
        "out",
        "loud",
    ];
    let p = peeled(p).unwrap_or(p);
    let Some(mut rest) = p.after(VERBS) else {
        return p.is(&["read it", "read that", "read this"]);
    };
    while !rest.words.is_empty() {
        let named = (1..=rest.words.len().min(4))
            .rev()
            .find(|n| app(rest.to(*n), Among::Exactly, cx).is_some());
        let from = rest.words.len() > 1 && rest.to(1).is(&["from", "by"]);
        let other = |p: Part| !p.has(&["now", "nobody", "not", "no", "never", "anyone"]);
        rest = match named {
            Some(n) => rest.from(n),
            None if from && other(rest.from(1).to(1)) => rest.from(2),
            None if rest.to(1).has(WORDS) => rest.from(1),
            None => return false,
        }
    }
    true
}
impl Orders {
    /// How an act of a model stands to them. `read` where something foreign
    /// was read: then only a request that is known to its last word counts.
    pub fn on(&self, act: &Act, read: bool, cx: &Context) -> Reader {
        let any = |is: &dyn Fn(&Act) -> bool| self.acts.iter().any(is);
        let same = any(&|a| same(a, act, cx) && self.by_as_much(a, act));
        // Most people say "close" for both. To quit is more than that word
        // says, and so it is not the very same.
        let quits = matches!(act, Act::Quit { force: false, .. })
            && any(&|a| matches!(a, Act::Close { .. }) && same_app(a, act, cx));
        // The words of a note may be put another way, and those of a search as
        // long as nobody else had a word in it.
        let kind = std::mem::discriminant(act);
        let words = matches!(
            act,
            Act::Note { .. } | Act::Remind { .. } | Act::Music { .. }
        ) || !read && matches!(act, Act::Web { .. });
        let words = words && any(&|a| std::mem::discriminant(a) == kind);
        if self.turned {
            Reader::Turned
        } else if same && (self.all || !read) || quits && !read {
            Reader::Same
        } else if !same && any(&|a| rivals(a, act, cx)) {
            Reader::Against
        } else if self.all && !words {
            Reader::Other
        } else {
            Reader::Unsure
        }
    }
    /// Whether a level goes by the amount that was said. "A little louder" has
    /// none, and there the one of the reader is a guess as well.
    fn by_as_much(&self, ours: &Act, act: &Act) -> bool {
        let by = |act: &Act| match act {
            Act::Level {
                to: Level::By(n), ..
            } => Some(*n),
            _ => None,
        };
        let said = |n: i8| self.numbers.contains(&n.unsigned_abs().into());
        by(ours) == by(act) || !by(ours).is_some_and(said)
    }
    /// The browser they name for this work in one.
    pub fn browser_for(&self, what: &Web) -> Option<&str> {
        let mut named = self.acts.iter().filter_map(|a| match a {
            Act::Web { browser, what: a } if same_page(a, what) => Some(browser.as_deref()),
            _ => None,
        });
        let first = named.next()?;
        named.all(|b| b == first).then_some(first).flatten()
    }
    /// Whether they do something with an app that needs no look into it.
    pub fn works(&self, app: &str, cx: &Context) -> bool {
        let app = settled(app, cx);
        let from_outside = |a: &&Act| !matches!(a, Act::Find { .. });
        let mut acts = self.acts.iter().filter(from_outside);
        acts.any(|a| task::app_of(a).is_some_and(|a| settled(a, cx) == app))
    }
    pub fn acts(&self) -> &[Act] {
        &self.acts
    }
    /// What they surely want done, or nothing where they changed their mind:
    /// which half they meant is not for this reader to say.
    pub fn sure(&self) -> Option<&[Act]> {
        (!self.turned).then_some(&self.acts)
    }
}
/// An app by the name this PC has for it, whatever it was called.
fn settled(name: &str, cx: &Context) -> String {
    [Among::Running, Among::Installed]
        .into_iter()
        .find_map(|among| match cx.apps.find(name, among) {
            Found::One(name) => Some(name),
            _ => None,
        })
        .unwrap_or_else(|| name.to_lowercase())
}
fn same_app(a: &Act, b: &Act, cx: &Context) -> bool {
    let name = |act| task::app_of(act).map(|n| settled(n, cx));
    name(a) == name(b)
}
/// Whether two acts do the same to the same thing. `ours` is the reader's.
fn same(ours: &Act, act: &Act, cx: &Context) -> bool {
    let low = |a: &str, b: &str| a.trim().eq_ignore_ascii_case(b.trim());
    match (ours, act) {
        // To close less than was asked for loses nothing.
        (Act::Quit { .. }, Act::Close { .. }) => same_app(ours, act, cx),
        (Act::Level { of: a, to: x }, Act::Level { of: b, to: y }) => {
            let of =
                a == b || matches!((a, b), (Of::App(_), Of::App(_))) && same_app(ours, act, cx);
            let step = |a: i8, b: i8| a.signum() == b.signum() && b.unsigned_abs() <= 20;
            of && (x == y || matches!((x, y), (Level::By(a), Level::By(b)) if step(*a, *b)))
        }
        (Act::Setting { name: a, to: x }, Act::Setting { name: b, to: y }) => {
            let ours = tune::resolve(a, x);
            // "Dark mode" and "on" make sense only together.
            let text = format!("{b} {y}");
            let theirs = match tune::resolve(b, y) {
                Some(w) if w.want == tune::Want::Unsaid => {
                    match setting(Part::new(&text, &tokens(&text)), cx) {
                        Some(Act::Setting { name, to }) => tune::resolve(&name, &to),
                        _ => None,
                    }
                }
                theirs => theirs,
            };
            match (ours, theirs) {
                (Some(a), Some(b)) => a.setting.id == b.setting.id && a.want == b.want,
                _ => low(a, b) && low(x, y),
            }
        }
        (Act::Link { to: a }, Act::Link { to: b }) => {
            links::find(b).is_some() && links::named(a) == links::named(b)
        }
        // A browser that they named and the act leaves out is another one.
        (
            Act::Web {
                browser: None,
                what: a,
            },
            Act::Web {
                browser: None,
                what: b,
            },
        ) => same_page(a, b),
        (
            Act::Web {
                browser: Some(_),
                what: a,
            },
            Act::Web { what: b, .. },
        ) => same_app(ours, act, cx) && same_page(a, b),
        (Act::Timer { length: a }, Act::Timer { length: b })
        | (Act::Alarm { when: a }, Act::Alarm { when: b })
        | (Act::Note { text: a }, Act::Note { text: b })
        | (Act::Photos { of: a }, Act::Photos { of: b }) => low(a, b),
        (Act::Remind { text: a, when: x }, Act::Remind { text: b, when: y }) => {
            low(a, b) && low(x, y)
        }
        _ => {
            let name = |act: &Act| match task::app_of(act) {
                Some(app) => task::choose(act.clone(), settled(app, cx)),
                None => act.clone(),
            };
            // `choose` puts a title in place of the name for music.
            ours == act || !matches!(act, Act::Music { .. }) && name(ours) == name(act)
        }
    }
}
/// Whether a model's work in a browser is what was asked for. To show the
/// results where the first was to be opened is less, and no other thing.
fn same_page(ours: &Web, theirs: &Web) -> bool {
    let low = |a: &str, b: &str| a.trim().eq_ignore_ascii_case(b.trim());
    match (ours, theirs) {
        (
            Web::Search {
                site: a,
                text: x,
                first,
            },
            Web::Search {
                site: b,
                text: y,
                first: opens,
            },
        ) => {
            let title = |site: &Option<String>| site.as_deref().and_then(links::title);
            title(a) == title(b) && low(x, y) && (*first || !opens)
        }
        // "Reddit" is reddit.com, and no page behind it.
        (Web::Open(a), Web::Open(b)) => {
            let home = |a: &str| links::named(a).is_some_and(|a| links::is_home(&a));
            links::named(a) == links::named(b)
                || home(a) && home(b) && links::title(a) == links::title(b)
        }
        (Web::Tab(a), Web::Tab(b)) | (Web::CloseTab(Some(a)), Web::CloseTab(Some(b))) => low(a, b),
        _ => ours == theirs,
    }
}
/// Whether an act is about the same thing as one the words order, and is
/// another one.
fn rivals(ours: &Act, act: &Act, cx: &Context) -> bool {
    match (ours, act) {
        (
            Act::Open { .. } | Act::Close { .. } | Act::Quit { .. },
            Act::Open { .. } | Act::Close { .. } | Act::Quit { .. },
        )
        | (Act::Place { .. }, Act::Place { .. })
        | (
            Act::Level { of: Of::App(_), .. } | Act::Mute { of: Of::App(_), .. },
            Act::Level { of: Of::App(_), .. } | Act::Mute { of: Of::App(_), .. },
        ) => same_app(ours, act, cx),
        (Act::Setting { name: a, to: x }, Act::Setting { name: b, to: y }) => {
            let id = |n: &str, to: &str| tune::resolve(n, to).map(|w| w.setting.id);
            id(a, x).is_some() && id(a, x) == id(b, y)
        }
        (
            Act::Level { of: a, .. } | Act::Mute { of: a, .. },
            Act::Level { of: b, .. } | Act::Mute { of: b, .. },
        ) => a == b,
        _ => false,
    }
}
/// A number in figures or in English words.
pub(crate) fn figure(text: &str) -> Option<u32> {
    part::figure(Part::new(text, &tokens(text)))
}
/// "Force quit Foo", "quit the Foo app", "quit Foo on my PC", where no app
/// goes by that name. A model could only say that it has no way to quit one.
/// The host says that there is none.
fn unknown(called: Part, p: Part) -> Option<Act> {
    let force = p.after(FORCE);
    let what = force.or_else(|| p.after(&["quit", "exit", "close"]))?;
    let what = what.before(ALL).unwrap_or(what);
    let name = what.before(&["app", "application", "program"]);
    let here = [" on my pc", " on my computer", " on this pc"];
    let sure = force.is_some() || name.is_some() || here.iter().any(|h| called.keys().contains(h));
    let bare = name.unwrap_or(what);
    let bare = bare.after(&["the", "my"]).unwrap_or(bare);
    (sure && bare.words.len() <= 3 && !bare.has(&["this", "all", "and"])).then(|| Act::Quit {
        app: Some(bare.said()),
        force: force.is_some(),
    })
}
/// The whole app, and not one window of it.
const ALL: &[&str] = &[
    "completely",
    "entirely",
    "fully",
    "altogether",
    "all the way",
    "for good",
    "from the tray",
    "from the system tray",
    "in the background",
];
const FORCE: &[&str] = &["force quit", "force close", "force-quit", "force-close"];

/// "And Discord", behind "quit Steam": the same with another app.
fn as_well(called: Part, name: Part, cx: &Context) -> Option<Act> {
    let last = cx.last?;
    called.after(&["and", "also", "now", "then"])?;
    let act = last.act.as_ref().filter(|a| a.class() < Class::Ask)?;
    task::app_of(act)?;
    let name = name.before(&["too", "as well", "also"]).unwrap_or(name);
    if name.is(PRONOUNS) {
        return None;
    }
    Some(task::choose(act.clone(), app(name, Among::Exactly, cx)?))
}
/// The request without the name it calls Sable by.
fn addressed(mut p: Part) -> Part {
    while let Some(rest) = p.after(&["hey sable", "hey", "okay", "ok", "sable", "please"]) {
        p = rest
    }
    p
}
/// The request without what people put around it: "Hey Sable, could you … for
/// me please". Nothing where it says what not to do, or when.
fn peeled(p: Part) -> Option<Part> {
    let mut p = addressed(p);
    const BEFORE: &[&str] = &[
        "please",
        "can you",
        "could you",
        "would you",
        "will you",
        "i want you to",
        "i need you to",
        "i'd like you to",
        "i would like you to",
        "i want to",
        "i'd like to",
        "go ahead and",
        "just",
        "and",
        "then",
        "also",
        "so",
        "now",
        "well",
        "actually",
        "let's",
    ];
    while let Some(rest) = p.after(BEFORE) {
        p = rest
    }
    // A microphone's own way to write the name.
    if let Some(rest) = p.after(&["stable"]).filter(|_| p.cut_after(1)) {
        p = rest
    }
    const NOT: &[&str] = &[
        "don't", "dont", "do not", "never", "not", "if", "when", "unless", "once", "while",
    ];
    if p.after(NOT).is_some() {
        return None;
    }
    while let Some(rest) = p.before(MANNERS) {
        p = rest
    }
    Some(p)
}
/// Everyday words at the end of a request.
const MANNERS: &[&str] = &[
    "please",
    "for me",
    "right now",
    "now",
    "thanks",
    "thank you",
    "on my pc",
    "on my computer",
    "on this pc",
    "on this computer",
    "on windows",
    "real quick",
];
/// What stands for the app of the last act.
const PRONOUNS: &[&str] = &["it", "that", "that one", "this one", "that app"];

/// Several things in one sentence. Each is known by itself, or by the verb of
/// the one before it: "quit Steam, Discord and Epic".
fn several(whole: Part, cx: &Context) -> Option<Vec<Act>> {
    let parts = whole.parts();
    if parts.len() < 2 || parts.len() > MOST {
        return None;
    }
    let mut acts: Vec<Act> = vec![];
    // Within the sentence "it" is what was said just before.
    let mut last = cx.last.cloned();
    let mut verbs: Vec<Vec<Word>> = vec![];
    // The act those words are from.
    let mut first = 0;
    let mut named = None;
    for (i, (start, part)) in parts.iter().enumerate() {
        let part = peeled(*part)?;
        // A note or a reminder keeps every word that comes after it.
        if let Some(act) = peeled(whole.from(*start)).and_then(kept) {
            if matches!(act, Act::Note { .. } | Act::Remind { .. }) {
                acts.push(act);
                return Some(acts);
            }
        }
        let here = Context {
            last: last.as_ref(),
            ..*cx
        };
        // What is looked for in a browser runs on as well.
        if i > 0 && named.is_none() {
            let more = peeled(whole.from(*start)).and_then(|rest| browser::acts(rest, &here));
            if let Some(more) = more {
                acts.extend(more);
                return Some(acts);
            }
        }
        let own = named
            .take()
            .and_then(|app: String| about(part, &app, cx))
            .or_else(|| one(part, &here))
            .filter(|_| !part.quoted());
        let inherits = own.is_none();
        let act = own.or_else(|| {
            // The same kind of act with the words of the one before.
            let kind = std::mem::discriminant(acts.last()?);
            verbs.iter().find_map(|verb| {
                let words = [verb.as_slice(), part.words].concat();
                one(Part::new(part.text, &words), &here)
                    .filter(|act| std::mem::discriminant(act) == kind)
            })
        });
        match act {
            Some(act) => {
                if !inherits {
                    verbs = (1..=2.min(part.words.len()))
                        .rev()
                        .map(|n| part.words[..n].to_vec())
                        .collect();
                    first = acts.len()
                } else if let (true, Act::Level { to, .. }) = (part.has(&["by"]), &act) {
                    // "Turn down Spotify and Discord by 20" says it of both.
                    let by = *to;
                    for act in acts.iter_mut().skip(first) {
                        if let Act::Level { to, .. } = act {
                            *to = by
                        }
                    }
                }
                last = Some(Last::of(&act));
                // Said twice, as people do when they are not sure that they
                // were heard. "Next song. Next song." is two songs.
                if acts.last() != Some(&act) || task::adds_up(&act) {
                    acts.push(act)
                }
            }
            // "Discord is annoying me, close it" says which app at first.
            None if acts.is_empty() && i + 1 < parts.len() => {
                named = Some(complains(part, cx)?);
            }
            // "…, it's frozen": why, and nothing to do.
            None if reason(part, &acts) && i + 1 == parts.len() => {}
            None => return None,
        }
    }
    (!acts.is_empty()).then_some(acts)
}
/// The app a complaint is about: "Premiere is frozen".
fn complains(p: Part, cx: &Context) -> Option<String> {
    let (name, _) = p.parted_first(&["is", "won't", "keeps", "has", "doesn't", "isn't"])?;
    app(name, Among::Running, cx)
}
/// Why something is to be closed or made quieter. What is no such reason can
/// take the request back: "close Chrome, I'm still using it".
fn reason(p: Part, acts: &[Act]) -> bool {
    const WHY: &[&str] = &[
        "frozen",
        "froze",
        "freezing",
        "freezes",
        "stuck",
        "hanging",
        "hangs",
        "hung",
        "crashed",
        "crashing",
        "crashes",
        "unresponsive",
        "broken",
        "slow",
        "laggy",
        "lagging",
        "lags",
        "loud",
        "noisy",
        "quiet",
        "bright",
        "dark",
        "annoying",
        "distracting",
        "bored",
        "tired",
        "done",
        "finished",
        "late",
    ];
    // "I'm not done" takes it back, and "it's not responding" does not.
    const NOT: &[&str] = &["not", "isn't", "never", "won't", "doesn't", "ain't"];
    const FAILS: &[&str] = &["responding", "respond", "working", "work", "moving", "stop"];
    let begins = &["it's", "it is", "because", "since", "i'm", "i am", "it"];
    let back = &[
        "still", "using", "but", "joking", "kidding", "yet", "until", "almost", "nearly", "soon",
        "later", "minute", "minutes", "hour", "hours",
    ];
    // Whoever is on a call wants it quiet. The call may be what would end.
    const BUSY: &[&str] = &[
        "call",
        "meeting",
        "class",
        "phone",
        "recording",
        "presenting",
        "streaming",
        "working",
        "reading",
        "sleeping",
        "busy",
    ];
    // "I'm not done working" says that they are at it, and not that it fails.
    const THEIRS: &[&str] = &["i'm", "i am", "i", "we", "we're", "my", "done", "finished"];
    let ends = |a: &Act| matches!(a, Act::Close { .. } | Act::Quit { .. } | Act::Power { .. });
    let why = match p.has(NOT) {
        true => p.has(FAILS) && !p.has(THEIRS),
        false => p.has(WHY) || p.has(BUSY) && !acts.iter().any(ends),
    };
    p.after(begins).is_some() && why && !p.has(back)
}
/// A request about "it", where the sentence has just named the app.
fn about(p: Part, app: &str, cx: &Context) -> Option<Act> {
    let last = Last {
        app: Some(app.to_owned()),
        ..Default::default()
    };
    let here = Context {
        last: Some(&last),
        ..*cx
    };
    one(p, &here).filter(|act| task::app_of(act) == Some(app))
}

/// One thing to do, with every word spoken for.
fn one(p: Part, cx: &Context) -> Option<Act> {
    if let Some(act) = kept(p) {
        return Some(act);
    }
    // These speak of something before them, and mean nothing without it.
    if p.is(OTHER) || p.is(AGAIN) || p.is(MORE) || p.is(LESS) {
        return follows(p, cx);
    }
    browser::act(p, cx)
        .or_else(|| known(p, cx))
        .or_else(|| known(p.before(&["again"])?, cx))
}
fn known(p: Part, cx: &Context) -> Option<Act> {
    follows(p, cx)
        .or_else(|| sable(p, cx))
        .or_else(|| place(p, cx))
        .or_else(|| media(p, cx))
        .or_else(|| sound::sound(p, cx))
        .or_else(|| ends(p, cx, false))
        .or_else(|| opens(p, cx, false))
        .or_else(|| page(p, cx))
        .or_else(|| setting(p, cx))
        .or_else(|| searches(p, cx))
        .or_else(|| ends(p, cx, true))
        .or_else(|| opens(p, cx, true))
}

// ---- Questions about this PC ----

/// What can be answered from the state of the PC. All other questions are for
/// the model, "how do I" first of all.
fn question(p: Part) -> Option<Act> {
    let p = addressed(p);
    if p.is(&[
        "what's playing",
        "what is playing",
        "what's playing right now",
        "what song is this",
        "what song is playing",
        "what song is that",
        "what is this song",
        "what's this song",
        "what's the name of this song",
        "who sings this",
        "who is singing",
        "who's singing",
        "which song is this",
    ]) {
        return Some(Act::Media {
            player: None,
            key: Key::Now,
        });
    }
    // "What's using all my memory" wants to know which app it is.
    if p.after(&["how do", "how can", "how to", "why", "should", "explain"])
        .is_some()
        || p.has(&["using", "eating", "taking", "hogging", "slowing"])
    {
        return None;
    }
    let found = tune::find(&p.said());
    let [wish] = found.as_slice() else {
        return None;
    };
    (wish.want == tune::Want::Read && wish.score >= SURE).then(|| {
        let (name, to) = wish.said();
        Act::Setting { name, to }
    })
}

// ---- What is written down as it was said ----

/// Notes, reminders and timers. Their words are the person's own text, so
/// nothing in it is read as a second request.
fn kept(p: Part) -> Option<Act> {
    if p.is(&[
        "open notes",
        "open my notes",
        "show my notes",
        "show reminders",
        "show my reminders",
        "show alarms",
        "open reminders",
    ]) {
        return Some(Act::Notebook);
    }
    if let Some(text) = p.after(&[
        "take a note that",
        "take a note",
        "make a note that",
        "make a note",
        "save a note",
        "save note",
        "add a note",
        "note that",
        "write down that",
        "write this down",
        "write down",
        "jot down",
    ]) {
        return Some(Act::Note { text: text.said() });
    }
    if let Some(p) = p.after(&["remind me"]) {
        // "Remind me why I should" wants to be told.
        let asks = p.to(1).is(&["why"]) || p.to(1).is(&["how"]) || p.to(1).is(&["who"]);
        return (!asks).then(|| remind(p));
    }
    if let Some(when) = p.after(&[
        "set an alarm",
        "set alarm",
        "set my alarm",
        "wake me up",
        "wake me",
    ]) {
        return Some(Act::Alarm { when: when.said() });
    }
    if p.is(&[
        "stop timer",
        "stop my timer",
        "stop the timer",
        "cancel timer",
        "cancel my timer",
        "cancel the timer",
        "end the timer",
    ]) {
        return Some(Act::StopTimer);
    }
    let timer = p
        .after(&[
            "set a timer",
            "set timer",
            "start a timer",
            "start timer",
            "timer",
        ])
        .or_else(|| {
            let p = p.after(&["set", "start"]).unwrap_or(p);
            p.after(&["a", "an"]).unwrap_or(p).before(&["timer"])
        })?;
    let length = timer.after(&["for", "of"]).unwrap_or(timer);
    length.is_length().then(|| Act::Timer {
        length: length.said(),
    })
}
/// "to call mom at 6 PM", "in 20 minutes to check the oven", "tomorrow
/// morning to take out the trash".
fn remind(p: Part) -> Act {
    let act = |text: Part, when: String| Act::Remind {
        text: text.said(),
        when,
    };
    if p.after(&["to"]).is_none() {
        if let Some((when, text)) = p.parted_first(&["to"]) {
            if when
                .after(&["in", "at", "on", "tomorrow", "tonight", "next"])
                .is_some()
                || when.is(&["tomorrow", "tonight"])
            {
                return act(text, when.said());
            }
        }
    }
    let text = p.after(&["to", "about", "that"]).unwrap_or(p);
    let when = ["in", "at", "tomorrow", "tonight"]
        .iter()
        .filter_map(|word| text.last_of(word))
        .filter(|at| *at > 0)
        .max();
    match when {
        Some(at) => act(text.to(at), text.from(at).said()),
        None => act(text, String::new()),
    }
}

// ---- What follows on the last act ----

fn follows(p: Part, cx: &Context) -> Option<Act> {
    if p.is(&[
        "undo",
        "undo that",
        "undo it",
        "undo this",
        "put it back",
        "put that back",
        "change it back",
        "take that back",
        "revert that",
        "revert it",
    ]) {
        return Some(Act::Undo);
    }
    let last = cx.last?;
    let act = last.act.as_ref();
    if let Some(act) = browser::follows(p, last) {
        return Some(act);
    }
    if last.rest.is_some() && p.is(GO_ON) {
        return last.rest.clone();
    }
    if p.is(OTHER) {
        let [other] = last.others.as_slice() else {
            return None;
        };
        return Some(task::choose(act?.clone(), other.clone()));
    }
    if p.is(AGAIN) {
        // What is asked first is asked for in full.
        return act.filter(|a| a.class() < Class::Ask).cloned();
    }
    // "More" goes on in the direction of the last step.
    let (more, less) = (p.is(MORE), p.is(LESS));
    if more || less {
        let small = p.words.len() > 1 && !p.is(&["even more", "not that much"]);
        return match act? {
            Act::Level {
                of,
                to: Level::By(n),
            } => {
                let step = if small { 5 } else { 10 };
                let up = (*n > 0) == more;
                Some(Act::Level {
                    of: of.clone(),
                    to: Level::By(if up { step } else { -step }),
                })
            }
            Act::Setting { to, .. } if more && to.starts_with(['+', '-']) => act.cloned(),
            _ => None,
        };
    }
    // A switch that was just touched: "turn it back on".
    if let Some(Act::Setting { name, to }) = act {
        let on = p.is(&["turn it on", "turn it back on", "back on", "on again"]);
        let off = p.is(&["turn it off", "turn it back off", "back off", "off again"]);
        if (on || off) && matches!(to.as_str(), "on" | "off") {
            return Some(Act::Setting {
                name: name.clone(),
                to: if on { "on" } else { "off" }.into(),
            });
        }
    }
    // "Turn it up" after a change of the brightness, which goes by two names.
    let bright = |to: Level| match act? {
        Act::Level { of, .. } if *of == Of::Screen => Some(Act::Level { of: of.clone(), to }),
        Act::Setting { name, to: was } if name.starts_with("brightness") && !was.is_empty() => {
            Some(Act::Setting {
                name: name.clone(),
                to: match to {
                    Level::By(n) => format!("{n:+}"),
                    Level::To(n) | Level::Of(n) => n.to_string(),
                },
            })
        }
        _ => None,
    };
    let to = p.after(&[
        "set it to",
        "set that to",
        "make it",
        "put it at",
        "put it to",
        "change it to",
        "turn it up to",
        "turn it down to",
    ]);
    if let Some(n) = to.and_then(percent) {
        return bright(Level::To(n));
    }
    let (p, step) = match p.before(&["a bit", "a little", "a little bit", "slightly"]) {
        Some(p) => (p, 5),
        None => (p, 10),
    };
    if p.is(&["turn it up", "turn that up", "brighter", "up"]) {
        return bright(Level::By(step));
    }
    if p.is(&["turn it down", "turn that down", "darker", "dimmer", "down"]) {
        return bright(Level::By(-step));
    }
    None
}
const GO_ON: &[&str] = &[
    "go on",
    "go ahead",
    "go on with it",
    "continue",
    "carry on",
    "keep going",
    "finish it",
    "do the rest",
];
const OTHER: &[&str] = &[
    "the other one",
    "no the other one",
    "i meant the other one",
    "not that one",
    "the other",
];
const AGAIN: &[&str] = &[
    "do that again",
    "do it again",
    "do the same again",
    "again",
    "once more",
    "one more time",
    "repeat that",
];
const MORE: &[&str] = &[
    "more",
    "a bit more",
    "a little more",
    "a little bit more",
    "even more",
    "some more",
];
const LESS: &[&str] = &["less", "a bit less", "a little less", "not that much"];

// ---- Sable's own settings ----

fn sable(p: Part, cx: &Context) -> Option<Act> {
    let words = p.said();
    spoken_settings::parse(&words, cx.prefs).map(|_| Act::Sable { words })
}

// ---- Names ----

/// The app that is meant, or nothing. A name that fits several is kept as it
/// was said, and the host asks which.
fn app(p: Part, among: Among, cx: &Context) -> Option<String> {
    if p.is(PRONOUNS) {
        return cx.last?.app.clone();
    }
    let bare = p.after(&["the", "my"]).unwrap_or(p);
    // "Zoom" is what "the Zoom app" means, and "Photos app" may be a name.
    let short = bare.before(&[
        "app",
        "application",
        "program",
        "window",
        "windows",
        "process",
    ]);
    [Some(bare), short].into_iter().flatten().find_map(|p| {
        // A path, a switch or a quoted text is no name of an app.
        let said = p.said();
        if said.contains(['\\', '/', '"', '|', '<', '>']) || said.contains("..") {
            return None;
        }
        match cx.apps.find(&said, among) {
            Found::One(name) => Some(name),
            Found::Several(_) => Some(said),
            Found::None => None,
        }
    })
}
/// The window in front, or that of an app.
enum Target {
    Front,
    App(String),
}
fn target(p: Part, among: Among, cx: &Context) -> Option<Target> {
    // "Close it" with nothing done before means what is in sight.
    if current_window(&p.said()) || p.is(&["it"]) && cx.last.is_none_or(|l| l.app.is_none()) {
        return Some(Target::Front);
    }
    app(p, among, cx).map(Target::App)
}
impl Target {
    fn name(self) -> Option<String> {
        match self {
            Self::Front => None,
            Self::App(name) => Some(name),
        }
    }
}

// ---- Opening ----

fn opens(p: Part, cx: &Context, loose: bool) -> Option<Act> {
    let plain = p.after(&[
        "open up",
        "open",
        "launch",
        "start up",
        "pull up",
        "fire up",
        "boot up",
        "switch over to",
        "switch to",
        "switch back to",
    ]);
    let what = plain
        // These are said of many things that are no app.
        .or_else(|| {
            p.after(&[
                "start",
                "bring up",
                "go back to",
                "go to",
                "take me to",
                "bring back",
                "show me",
                "run",
            ])
        })
        .or_else(|| {
            let what = p.after(&["bring", "get", "pull"])?;
            what.before(&["to the front", "forward", "to front", "up", "back up"])
        })?;
    let among = match (loose, plain) {
        (false, _) => Among::Exactly,
        (true, Some(_)) => Among::Installed,
        (true, None) => Among::Named,
    };
    if !loose {
        if let Some(act) = named_place(what, cx) {
            return Some(act);
        }
    }
    let app = app(what, among, cx)?;
    Some(Act::Open { app })
}
/// A folder, a site or an address, unless an app goes by that very name.
fn named_place(what: Part, cx: &Context) -> Option<Act> {
    let what = what
        .before(&["website", "site", "in my browser"])
        .unwrap_or(what);
    if app(what, Among::Exactly, cx).is_some() {
        return None;
    }
    let to = links::named(&what.said())?;
    Some(Act::Link { to })
}

// ---- Closing and quitting ----

fn ends(p: Part, cx: &Context, loose: bool) -> Option<Act> {
    // A guess at a name is only ever one that runs.
    let among = if loose {
        Among::Running
    } else {
        Among::Exactly
    };
    if let Some(what) = p.after(FORCE) {
        let app = target(what, among, cx)?.name();
        return Some(Act::Quit { app, force: true });
    }
    let whole = |what: Part, whole: bool| -> Option<Act> {
        let rest = what.before(ALL);
        let app = target(rest.unwrap_or(what), among, cx)?.name();
        if let Some(tab) = browser::one_tab(rest.unwrap_or(what), app.as_deref(), cx) {
            return Some(tab);
        }
        // "Quit it" says "stop that" as well. Only what is known is ended.
        if whole && app.is_none() && what.is(PRONOUNS) {
            return None;
        }
        Some(if whole || rest.is_some() {
            Act::Quit { app, force: false }
        } else {
            Act::Close { app }
        })
    };
    if let Some(what) = p.after(&[
        "fully quit",
        "completely quit",
        "entirely quit",
        "fully close",
        "completely close",
        "entirely close",
        "close out of",
        "close out",
        "close all",
        "quit out of",
        "exit out of",
        "get out of",
        "quit",
        "exit",
        "terminate",
        "kill",
        // How a microphone writes it down now and then.
        "quite",
        "quid",
    ]) {
        return whole(what, true);
    }
    if let Some(what) = p.after(&["close", "clothes", "cloths"]) {
        return whole(what, false);
    }
    // These are said of settings too, and those come first.
    if !loose {
        return None;
    }
    let what = p
        .after(&[
            "shut down",
            "turn off",
            "switch off",
            "get rid of",
            "stop",
            "end",
        ])
        .or_else(|| p.after(&["shut"])?.before(&["down", "off"]))
        .or_else(|| p.after(&["turn", "switch"])?.before(&["off"]))?;
    if what.is(PRONOUNS) && p.after(&["stop", "end"]).is_some() {
        return None;
    }
    let app = app(what, Among::Running, cx)?;
    if let Some(tab) = browser::one_tab(what, Some(&app), cx) {
        // "Turn it off" is said of a video as well, and stops that.
        return (!p.has(&["off"])).then_some(tab);
    }
    Some(Act::Quit {
        app: Some(app),
        force: false,
    })
}

// ---- Windows ----

fn place(p: Part, cx: &Context) -> Option<Act> {
    let at = |what: Part, to: Place| {
        let target = target(what, Among::Exactly, cx).or_else(|| target(what, Among::Running, cx));
        target.map(|t| Act::Place { app: t.name(), to })
    };
    for (verbs, to) in [
        (&["minimize", "minimise"][..], Place::Minimized),
        (&["maximize", "maximise"][..], Place::Maximized),
        (
            &["restore", "unmaximize", "unmaximise", "unminimize"][..],
            Place::Restored,
        ),
        (&["pin", "always on top"][..], Place::OnTop),
        (&["unpin"][..], Place::NotOnTop),
    ] {
        if let Some(what) = p.after(verbs) {
            let what = what.before(&["on top", "to the top"]).unwrap_or(what);
            return at(what, to);
        }
    }
    let what = p.after(&[
        "put", "move", "snap", "place", "make", "keep", "send", "throw",
    ])?;
    if let Some(what) = what.before(&["full screen", "fullscreen", "as big as possible"]) {
        return at(what, Place::Maximized);
    }
    if let Some(what) = what.before(&["always on top", "on top"]) {
        return at(what, Place::OnTop);
    }
    for (side, to) in [("left", Place::Left), ("right", Place::Right)] {
        let ways = [
            format!("on the {side} side"),
            format!("to the {side} side"),
            format!("on the {side}"),
            format!("to the {side}"),
            format!("on my {side}"),
            side.to_owned(),
        ];
        let ways: Vec<&str> = ways.iter().map(String::as_str).collect();
        if let Some(what) = what.before(&ways) {
            return at(what, to);
        }
    }
    let (what, screen) = what.parted(&["to", "on", "onto"])?;
    let screen = screen.after(&["my", "the"]).unwrap_or(screen);
    screen
        .is(&[
            "other monitor",
            "other screen",
            "other display",
            "second monitor",
            "second screen",
            "second display",
            "next monitor",
            "next screen",
            "next display",
        ])
        .then(|| at(what, Place::NextScreen))
        .flatten()
}

// ---- Players ----

/// What every player understands. Nothing here looks for a song.
fn media_key(p: Part) -> Option<Key> {
    let keys = p.keys().replace(" the ", " ").replace(" this ", " ");
    Some(match keys.as_str() {
        "play" | "play music" | "play some music" | "play my music" | "resume" | "resume music"
        | "resume song" | "resume playback" | "resume playing" | "unpause" | "unpause music"
        | "unpause it" | "keep playing" | "continue playing" => Key::Play,
        "pause" | "pause it" | "pause this" | "pause music" | "pause song" | "pause video"
        | "pause playback" | "pause playing" | "stop music" | "stop song" | "stop playing"
        | "stop playing music" | "stop playback" => Key::Pause,
        "next" | "next song" | "next track" | "play next song" | "play next track" | "skip"
        | "skip it" | "skip this" | "skip one" | "skip song" | "skip track"
        | "skip to next song" | "skip to next track" | "go to next song" | "go to next track" => {
            Key::Next
        }
        "previous"
        | "previous song"
        | "previous track"
        | "play previous song"
        | "play previous track"
        | "go to previous song"
        | "last song"
        | "go back a song"
        | "go back one song"
        | "go back a track" => Key::Previous,
        "restart song"
        | "restart track"
        | "start song over"
        | "start over"
        | "start song again"
        | "play it from beginning"
        | "play song from beginning"
        | "play from beginning"
        | "from beginning" => Key::Seek(0),
        "shuffle" | "shuffle my music" | "shuffle music" | "turn on shuffle"
        | "turn shuffle on" | "shuffle on" => Key::Shuffle(true),
        "turn off shuffle" | "turn shuffle off" | "shuffle off" | "stop shuffling" => {
            Key::Shuffle(false)
        }
        "repeat song"
        | "repeat track"
        | "loop song"
        | "loop it"
        | "repeat it"
        | "play song on repeat"
        | "put song on repeat"
        | "play it on repeat"
        | "play song over and over"
        | "play same song over and over"
        | "play it over and over"
        | "keep playing song"
        | "keep playing same song"
        | "keep repeating song"
        | "repeat one" => Key::RepeatOne,
        "repeat" | "repeat all" | "turn on repeat" | "turn repeat on" | "repeat on" => {
            Key::RepeatAll
        }
        "turn off repeat" | "turn repeat off" | "repeat off" | "stop repeating" => Key::RepeatOff,
        "like song"
        | "like track"
        | "love song"
        | "favorite song"
        | "favourite song"
        | "add song to my favorites"
        | "add song to my favourites" => Key::Favourite(true),
        "unlike song" | "unfavorite song" | "unfavourite song" => Key::Favourite(false),
        _ => return skip(p).or_else(|| moment(p)).or_else(|| loved(p)),
    })
}
/// "I love this track, remember that I like it". The first half alone only
/// tells something, and asks for nothing.
fn loved(p: Part) -> Option<Key> {
    let rest = p.after(&["i really love", "i really like", "i love", "i like"])?;
    let rest = rest.after(SONG)?;
    rest.is(&[
        "remember that i like it",
        "remember that i love it",
        "remember that",
        "remember it",
        "like it",
        "save it",
        "mark it as liked",
        "add it to my favorites",
        "add it to my favourites",
        "add it to my liked songs",
    ])
    .then_some(Key::Favourite(true))
}
/// What plays now, as people point at it.
const SONG: &[&str] = &[
    "the song that's on",
    "the song that is on",
    "the song that's playing",
    "the song that is playing",
    "the song playing now",
    "the current song",
    "this same song",
    "this song",
    "this track",
    "this tune",
    "this one",
    "the song",
    "the track",
];
/// "Go to two minutes ten in this song", "skip to 2:10", "jump to the one
/// minute mark".
fn moment(p: Part) -> Option<Key> {
    let song = p.parted(&["in", "of", "into"]);
    let song = song.filter(|(_, of)| of.is(SONG) || of.is(&["it"]));
    let to = song.map_or(p, |(to, _)| to);
    let (to, plain) = match to.after(&["skip to", "jump to", "seek to", "fast forward to"]) {
        Some(to) => (to, true),
        // This is said of many places.
        None => (
            to.after(&["go to", "go back to", "start at", "play from"])?,
            false,
        ),
    };
    let to = to.after(&["the", "minute"]).unwrap_or(to);
    let (to, mark) = match to.before(&["mark"]) {
        Some(to) => (to, true),
        None => (to, false),
    };
    if let [one] = to.words {
        let (minutes, seconds) = one.key.split_once(':')?;
        let (m, s): (u32, u32) = (minutes.parse().ok()?, seconds.parse().ok()?);
        return (m < 600 && s < 60 && seconds.len() == 2).then_some(Key::Seek(m * 60 + s));
    }
    if song.is_none() && !plain && !mark {
        return None;
    }
    let count = |p: Part| match p.is(&["a", "an", "one"]) {
        true => Some(1),
        false => part::figure(p),
    };
    const SECONDS: &[&str] = &["seconds", "second", "secs", "sec"];
    let minutes = to.words.iter().position(|w| {
        let unit = ["minute", "minutes", "min", "mins"];
        unit.contains(&w.key.as_str())
    });
    let at = match minutes {
        None => count(to.before(SECONDS)?)?,
        Some(at) => {
            let m = count(to.to(at))?.checked_mul(60)?;
            let rest = to.from(at + 1);
            let rest = rest.after(&["and"]).unwrap_or(rest);
            let s = match rest.words {
                [] => 0,
                _ => count(rest.before(SECONDS).unwrap_or(rest)).filter(|s| *s < 60)?,
            };
            m + s
        }
    };
    (at < 36_000).then_some(Key::Seek(at))
}
/// "Skip ahead thirty seconds", "rewind 10 seconds", "go back a minute".
fn skip(p: Part) -> Option<Key> {
    let forth = p.after(&[
        "skip ahead",
        "skip forward",
        "fast forward",
        "go forward",
        "jump ahead",
        "jump forward",
    ]);
    let back = p.after(&["rewind", "skip back", "go back", "jump back"]);
    let (way, length) = match (forth, back) {
        (Some(p), _) => (1, p),
        (_, Some(p)) => (-1, p),
        _ => return None,
    };
    let length = length.after(&["by", "for"]).unwrap_or(length);
    let (n, unit) = length.split_at(length.words.len().checked_sub(1)?)?;
    let n = if n.is(&["a", "an", "one"]) {
        1
    } else {
        part::figure(n)?
    };
    let seconds = match unit.keys().as_str() {
        "second" | "seconds" | "sec" | "secs" => n,
        "minute" | "minutes" | "min" => n.checked_mul(60)?,
        _ => return None,
    };
    let seconds = i32::try_from(seconds).ok().filter(|n| *n <= 3600)?;
    Some(Key::Skip(way * seconds))
}
fn media(p: Part, cx: &Context) -> Option<Act> {
    if let Some(key) = media_key(p) {
        return Some(Act::Media { player: None, key });
    }
    // "Pause the music on Spotify", "next song in Apple Music".
    if let Some((what, name)) = p.parted(&["on", "in"]) {
        if let (Some(key), Some(player)) = (media_key(what), app(name, Among::Exactly, cx)) {
            let player = Some(player);
            return Some(Act::Media { player, key });
        }
    }
    for (verbs, key) in [
        (&["pause", "stop playing"][..], Key::Pause),
        (&["resume", "unpause", "play"][..], Key::Play),
        (&["shuffle"][..], Key::Shuffle(true)),
    ] {
        if let Some(player) = p.after(verbs).and_then(|n| app(n, Among::Exactly, cx)) {
            let player = Some(player);
            return Some(Act::Media { player, key });
        }
    }
    music(p, cx)
}
/// A song, an album or a playlist, only where the words leave no doubt that it
/// is one. "Play something relaxing" is for the model.
fn music(p: Part, cx: &Context) -> Option<Act> {
    let player = |p: Part, cx: &Context| {
        let here = app(p, Among::Exactly, cx).filter(|name| task::is_player(name));
        // One that is not here may have a site.
        here.or_else(|| Some(platform_win::players::called(&p.said())?.name.to_owned()))
    };
    // The player at the end, where one is named.
    let (body, on) = match p.parted(&["on", "in", "from"]) {
        Some((body, name)) => match player(name, cx) {
            Some(name) => (body, Some(name)),
            None => (p, None),
        },
        None => (p, None),
    };
    let by = |what: Part| match what.parted(&["by"]) {
        Some((title, by)) => (title.said(), Some(by.said())),
        None => (what.said(), None),
    };
    if let Some(what) = body.after(&["play", "put on"]) {
        let act = |what: Music| {
            Some(Act::Music {
                player: on.clone(),
                what,
                then: Then::Play,
            })
        };
        if let Some(name) = artist(what) {
            return act(Music::Artist(name));
        }
        let plain = what.after(&["my", "the"]).unwrap_or(what);
        if let Some(name) = plain
            .before(&["playlist"])
            .or_else(|| plain.after(&["playlist called", "playlist"]))
        {
            return act(Music::Playlist(name.said()));
        }
        if let Some(what) = plain.after(&["album"]) {
            let (title, by) = by(what);
            return act(Music::Album { title, by });
        }
        if let Some(what) = plain.after(&["song", "track"]) {
            let (title, by) = by(what);
            return act(Music::Song { title, by });
        }
        if let (title, Some(by)) = by(what) {
            let by = Some(by);
            return act(Music::Song { title, by });
        }
        return on
            .is_some()
            .then(|| act(Music::Words(what.said())))
            .flatten();
    }
    let shows = ["search for", "look for", "find", "show me", "show", "open"];
    if let Some(what) = body.after(&shows).and_then(kind) {
        return Some(Act::Music {
            player: on,
            what,
            then: Then::Show,
        });
    }
    if let Some(name) = artist_elsewhere(body) {
        return Some(Act::Music {
            player: on,
            what: Music::Artist(name),
            then: Then::Play,
        });
    }
    let (what, list) = body
        .after(&["add", "put", "save"])?
        .parted(&["to", "on", "in"])?;
    let list = list.after(&["my", "the"]).unwrap_or(list);
    let playlist = list
        .before(&["playlist"])
        .or_else(|| list.after(&["playlist called", "playlist"]));
    // Many things can be added to many. Where the song is named as one, the
    // rest is the name of a list, unless it is known to be something else.
    let list = match playlist {
        Some(list) => list,
        None if !what.is(SONG) => return None,
        None if list.is(&["favorites", "favourites", "liked songs", "likes"]) => {
            let key = Key::Favourite(true);
            return Some(Act::Media { player: on, key });
        }
        None if list.has(&[
            "queue",
            "library",
            "repeat",
            "loop",
            "playlist",
            "playlists",
        ]) || app(list, Among::Exactly, cx).is_some() =>
        {
            return None
        }
        None => list,
    };
    let what = if what.is(SONG) || what.is(&["this", "it"]) {
        Music::This
    } else {
        let (title, by) = by(what.after(&["the song", "song"]).unwrap_or(what));
        Music::Song { title, by }
    };
    Some(Act::Music {
        player: on,
        what,
        then: Then::AddTo(list.said()),
    })
}

/// A playlist or a song that is to be shown, where it is called that.
fn kind(what: Part) -> Option<Music> {
    let mine = what.after(&["my", "the"]);
    let list = mine
        .and_then(|p| p.before(&["playlist"]))
        .or_else(|| what.after(&["a playlist called", "a playlist named"]))
        .or_else(|| mine?.after(&["playlist called", "playlist named", "playlist"]));
    if let Some(list) = list {
        return Some(Music::Playlist(list.said()));
    }
    let song = what.after(&["the song", "a song called", "a song named"])?;
    let (title, by) = match song.parted(&["by"]) {
        Some((title, by)) => (title.said(), Some(by.said())),
        None => (song.said(), None),
    };
    Some(Music::Song { title, by })
}
/// Whose music it is to be, where no song is named: "something by Nina
/// Simone", "some Billie Holiday".
fn artist(p: Part) -> Option<String> {
    let anything = [
        "something",
        "anything",
        "music",
        "songs",
        "tracks",
        "stuff",
        "a song",
        "a track",
        "some music",
        "some songs",
        "some tracks",
        "some stuff",
        "a few songs",
        "the music",
        "the songs",
    ];
    for way in anything {
        if let Some(name) = p.after(&[way]).and_then(|p| p.after(&["by"])) {
            return Some(name.said());
        }
    }
    // Without a "by" it has to look like a name. "Some Christmas Songs" does
    // too, and one word alone may be a kind of music.
    let name = p.after(&["some", "a bit of", "a little"])?;
    let kinds = [
        "music",
        "songs",
        "song",
        "hits",
        "tunes",
        "beats",
        "jazz",
        "blues",
        "rock",
        "pop",
        "metal",
        "techno",
        "house",
        "country",
        "soul",
        "folk",
        "radio",
        "sounds",
        "playlist",
        "album",
        "christmas",
        "classical",
        "hop",
        "rap",
        "podcast",
        "tracks",
        "noise",
    ];
    (name.words.len() > 1 && name.named() && !name.has(&kinds)).then(|| name.said())
}
/// The same in the other languages people speak to a player in. What they ask
/// for has to look like a name there: "algo de jazz" is none.
fn artist_elsewhere(p: Part) -> Option<String> {
    let p = p
        .before(&["bitte", "por favor", "per favore", "alsjeblieft"])
        .unwrap_or(p);
    let ways: [(&[&str], &[&str]); 6] = [
        (
            &["spiel mir", "spiel", "spiele"],
            &[
                "was von",
                "etwas von",
                "musik von",
                "songs von",
                "lieder von",
                "ein lied von",
            ],
        ),
        (
            &["ponme", "pon", "reproduce", "toca"],
            &[
                "algo de",
                "música de",
                "musica de",
                "canciones de",
                "una canción de",
            ],
        ),
        (
            &["mets-moi", "mets", "joue"],
            &[
                "quelque chose de",
                "de la musique de",
                "une chanson de",
                "des chansons de",
            ],
        ),
        (
            &["mettimi", "metti", "suona", "riproduci"],
            &["qualcosa di", "musica di", "canzoni di", "una canzone di"],
        ),
        (
            &["toca", "toque", "põe", "coloca"],
            &[
                "algo de",
                "alguma coisa de",
                "música de",
                "músicas de",
                "uma música de",
            ],
        ),
        (
            &["speel", "zet"],
            &["iets van", "wat van", "muziek van", "liedjes van"],
        ),
    ];
    let name = ways
        .iter()
        .find_map(|(verbs, of)| p.after(verbs)?.after(of))?;
    name.named().then(|| name.said())
}

// ---- Searching ----

fn searches(p: Part, cx: &Context) -> Option<Act> {
    if let Some(of) = p.after(&[
        "find photos of",
        "find photos named",
        "find pictures of",
        "look for photos of",
        "find a photo of",
        "find my photos of",
        "show me photos of",
        "find photos from",
    ]) {
        return Some(Act::Photos { of: of.said() });
    }
    if let Some(of) = p.after(&[
        "create a playlist of",
        "make a playlist of",
        "create a playlist for",
        "make a playlist for",
        "create a playlist with",
    ]) {
        return Some(Act::Songs { of: of.said() });
    }
    let find = ["search for", "look up", "look for", "find", "search"];
    let (what, whom) = match p.after(&find)?.parted(&["in", "on"]) {
        Some(both) if whom(both.1, cx).is_some() => (both.0, whom(both.1, cx)?),
        _ => {
            let (name, what) = p.after(&["search"])?.parted_first(&["for"])?;
            (what, whom(name, cx)?)
        }
    };
    let text = what.said();
    // The keys of a search would go to a password manager or a terminal. No
    // model is asked either: there is nothing it could do about it.
    let into = match &whom {
        Whom::App(name) => Some(name.as_str()),
        Whom::Front => cx.front,
    };
    let excluded = &cx.prefs.screen_context_excluded_apps;
    if into.is_some_and(|app| task::frame::closed(app, excluded)) {
        return Some(Act::Cannot {
            wish: p.said(),
            page: None,
        });
    }
    Some(match whom {
        Whom::App(name) if task::is_player(&name) => Act::Music {
            player: Some(name),
            what: kind(what).unwrap_or(Music::Words(text)),
            then: Then::Show,
        },
        Whom::App(name) => Act::Find {
            app: Some(name),
            text,
        },
        Whom::Front => Act::Find { app: None, text },
    })
}
/// Where to search: an app by its exact name, or the window in front. Sites
/// are for the browser.
enum Whom {
    App(String),
    Front,
}
fn whom(p: Part, cx: &Context) -> Option<Whom> {
    // "Find the mistakes in this" is about a text.
    if p.is(&["this", "it", "that"]) {
        return None;
    }
    target(p, Among::Exactly, cx).map(|target| match target {
        Target::Front => Whom::Front,
        Target::App(name) => Whom::App(name),
    })
}

// ---- Settings of Windows ----

/// How sure the table has to be. It lists what fits at all from 0.62 on, and
/// a request that is not certain goes to the model.
const SURE: f32 = 0.75;

fn page(p: Part, cx: &Context) -> Option<Act> {
    let what = p
        .after(&[
            "open up",
            "open",
            "show me",
            "show",
            "go to",
            "take me to",
            "bring up",
            "pull up",
        ])
        .unwrap_or(p);
    let what = what.after(&["the", "my"]).unwrap_or(what);
    if what.is(&[
        "settings",
        "windows settings",
        "settings app",
        "pc settings",
    ]) {
        return Some(Act::Page {
            name: "home".into(),
        });
    }
    let name = what
        .before(&["settings", "settings page", "setting", "preferences"])
        .or_else(|| what.after(&["settings for", "settings of"]))?;
    let name = name.after(&["windows"]).unwrap_or(name);
    // The settings inside an app are not on a page of Windows.
    if app(name, Among::Exactly, cx).is_some() {
        return None;
    }
    let found = tune::pages(&name.said());
    let [page] = found.as_slice() else {
        return None;
    };
    Some(Act::Page {
        name: page.name.clone(),
    })
}
/// Whether the words only tell how something is, or speak of what is on the
/// screen: "the wifi is off", "I don't want dark mode", "make this text
/// bigger". That it is "too bright" asks for less.
fn tells(p: Part) -> bool {
    const IS: &[&str] = &[
        "is", "are", "was", "were", "isn't", "aren't", "wasn't", "keeps", "turns", "goes", "stays",
        "stopped", "won't", "doesn't",
    ];
    const ORDERS: &[&str] = &[
        "make", "keep", "set", "turn", "let", "check", "be", "don't", "never",
    ];
    const HERE: &[&str] = &[
        "pc", "computer", "laptop", "machine", "screen", "display", "monitor", "device",
    ];
    let first = p.words.len().min(1);
    let states = !p.to(first).has(ORDERS) && p.from(first).has(IS) && !p.has(&["too", "so"]);
    let points = (0..p.words.len()).any(|n| {
        let next = p.from(n + 1);
        p.to(n + 1).from(n).is(&["this"]) && !next.to(next.words.len().min(1)).has(HERE)
    });
    states || points || p.after(&["i don't", "i dont", "i do not"]).is_some()
}
/// Whether it speaks of what starts with Windows, in words that say so.
fn by_itself(p: Part) -> bool {
    const WHEN: &[&str] = &[
        "startup",
        "start up",
        "autostart",
        "auto start",
        "automatically",
        "by itself",
        "by themselves",
        "on its own",
        "with windows",
        "with my pc",
        "with the pc",
        "with my computer",
        "with the computer",
        "at start",
        "on start",
        "at boot",
        "on boot",
        "at login",
        "on login",
        "at logon",
        "at sign in",
        "on sign in",
        "after boot",
        "after login",
    ];
    (0..p.words.len()).any(|n| {
        let rest = p.from(n);
        rest.is(WHEN) || rest.after(WHEN).is_some()
    })
}
fn setting(p: Part, cx: &Context) -> Option<Act> {
    // On a condition, or with an exception: more than the table can do.
    if p.has(&[
        "when", "if", "unless", "until", "once", "while", "except", "but", "without",
    ]) {
        return None;
    }
    if tells(p) {
        return None;
    }
    // "Dark mode inside Obsidian" is that app's own.
    if let Some((_, name)) = p.parted(&["in", "inside", "inside of", "within"]) {
        let windows = ["settings", "clock", "windows"];
        if !name.has(&windows) && app(name, Among::Exactly, cx).is_some() {
            return None;
        }
    }
    let words = p.said();
    let found = tune::find(&words);
    let best = found.first()?;
    if best.score < SURE || best.want == tune::Want::Unsaid {
        return None;
    }
    // What must not be done is not done, and nobody asked for its opposite:
    // "don't mute my microphone". That an app is not to start by itself, or to
    // send no more news, is said that way.
    let ends = matches!(best.want, tune::Want::Be(tune::Value::App(_, false)));
    if found.iter().any(|f| f.denied) && !ends {
        return None;
    }
    let (mut name, to) = best.said();
    match &best.want {
        // "My computer is slow" tells how it is. Nothing starts from that.
        tune::Want::Be(tune::Value::Do) if p.has(&["is", "are"]) => return None,
        // To check how something is does not change it, but for "check for
        // updates": "check my mic is on".
        tune::Want::Be(_)
            if p.after(&["check", "test"]).is_some() && !p.has(&["update", "updates"]) =>
        {
            return None
        }
        // The table takes its bare name for "not muted". Others hear what it
        // hears, so "my microphone" switches nothing on.
        tune::Want::Be(tune::Value::On(muted)) if name == "mic_mute" => {
            let says = match muted {
                true => &["mute", "muted", "off", "disable", "silence", "deactivate"][..],
                false => &["unmute", "unmuted", "on", "enable", "activate"][..],
            };
            if !p.has(says) {
                return None;
            }
        }
        // Nor does it to be shown it, or to name it: "my display".
        tune::Want::Be(want)
            if *want != tune::Value::Do && p.after(&["show me", "my"]).is_some() =>
        {
            return None
        }
        // The table takes any word for the name of the app.
        tune::Want::Be(tune::Value::App(app, _)) => {
            let named = tokens(app);
            self::app(Part::new(app, &named), Among::Named, cx)?;
            // "Keep the Discord window open" is about its window.
            if name == "startup_apps" && !by_itself(p) {
                return None;
            }
        }
        _ => {}
    }
    match name.as_str() {
        // "Make this sound friendlier" names no device.
        "sound_output" | "sound_input"
            if !p.has(&[
                "to", "through", "on", "use", "via", "output", "input", "default",
            ]) =>
        {
            return None
        }
        // The reader of sound had its turn. "No more Windows sounds" is not
        // the sound of the PC.
        "volume" | "mute"
            if !p.has(&["volume", "mute", "unmute", "louder", "quieter", "silence"]) =>
        {
            return None
        }
        // "Give me a second" is no wish for a clock with seconds, and "it's
        // dark in here" is about the room.
        "clock_seconds" if !p.has(&["seconds", "clock"]) => return None,
        "dark_mode" if p.after(&["it's", "its", "it is"]).is_some() => return None,
        // The table knows many words for one thing, and "open it again" is
        // near "start again" there. What ends work takes its own word, and
        // "it" was never the whole PC.
        "restart" | "shut_down" | "sign_out" | "sleep" | "lock" if p.has(&["it", "that"]) => {
            return None
        }
        // "Tom locked himself out" and "I have to go" order nothing.
        "lock" if !p.has(&["lock"]) => return None,
        "restart" if !p.has(&["restart", "reboot"]) => return None,
        "shut_down" if !p.has(&["shut", "shutdown", "power", "off", "down"]) => return None,
        "sign_out" if !p.has(&["sign", "log", "signout", "logout"]) => return None,
        "sleep" if !p.has(&["sleep", "asleep"]) => return None,
        "recycle_bin" if !p.has(&["bin", "trash"]) => return None,
        // The table has one row for both ways.
        "bluetooth_connect" if p.has(&["disconnect", "unpair"]) => {
            if p.has(&["unpair"]) {
                return None;
            }
            return Some(Act::Setting {
                name,
                to: format!("disconnect {to}"),
            });
        }
        // "Set my screen to never sleep" is about the screen.
        "sleep_time" if p.has(&["screen", "display", "monitor"]) => name = "screen_off_time".into(),
        _ => {}
    }
    if found.len() > 1 {
        // The same is wanted of two. The host asks which.
        return Some(Act::Setting { name: words, to });
    }
    Some(plain(name, to, &best.want))
}
/// Some rows of the table are acts of their own. A restart is asked first,
/// whichever way it was said.
fn plain(name: String, to: String, want: &tune::Want) -> Act {
    use tune::{Value, Want};
    let power = |kind| Act::Power { kind };
    let of = match name.as_str() {
        "volume" | "mute" => Of::Pc,
        "mic_volume" | "mic_mute" => Of::Microphone,
        "lock" => return power(Power::Lock),
        "sleep" => return power(Power::Sleep),
        "screen_off" => return power(Power::ScreenOff),
        "restart" => return power(Power::Restart),
        "shut_down" => return power(Power::ShutDown),
        "sign_out" => return power(Power::SignOut),
        "recycle_bin" => return power(Power::EmptyBin),
        _ => return Act::Setting { name, to },
    };
    match want {
        Want::Be(Value::On(on)) => Act::Mute { of, on: *on },
        Want::Be(Value::To(n)) if (0..=100).contains(n) => Act::Level {
            of,
            to: Level::To(*n as u8),
        },
        Want::Be(Value::By(n)) => Act::Level {
            of,
            to: Level::By((*n).clamp(-100, 100) as i8),
        },
        _ => Act::Setting { name, to },
    }
}

#[cfg(test)]
mod tests;
