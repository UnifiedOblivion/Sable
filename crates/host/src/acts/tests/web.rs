//! What Ask does in a browser, with two of them on the stand-in PC.
use super::*;
use hands::browser::{Closed, First, Steer, Steered, Tab, To};
use platform_win::insert::WindowIdentity;
use voice::acts::Web;

/// What the browsers of the stand-in have.
#[derive(Default)]
pub struct Browsers {
    /// The one Windows opens links with, by its file.
    usual: Option<String>,
    /// The tabs of each window, and which is in front.
    tabs: Vec<(Window, Vec<&'static str>, usize)>,
    /// What comes of the first result of a search.
    first: Option<First>,
    /// There is no page before this one.
    alone: bool,
    /// How many were opened. Each has a title of its own.
    pages: u64,
    /// What was opened last in a window.
    shown: Vec<(Window, u64)>,
    private: Vec<Window>,
    /// Nobody can tell whether one of these is private.
    unclear: Option<hands::Why>,
    /// Nobody has read these, and they are minimized.
    asleep: Vec<Window>,
    /// The page asks whether it may be left.
    asks: bool,
    /// It has asked, and nobody has answered yet.
    waits: bool,
    /// The doors of this PC in place of these, for a browser that is started
    /// on a desktop of its own.
    real: Option<Arc<Windows>>,
}
const CHROME: Window = (20, 7);
const VIVALDI: Window = (21, 7);

pub fn real(stand: &Stand) -> Option<Arc<Windows>> {
    stand.room().browsers.real.clone()
}
pub fn browser(stand: &Stand) -> Option<String> {
    stand.room().browsers.usual.clone()
}
pub fn browse(stand: &Stand, app: &discovery::Application, what: &str) -> bool {
    stand.note(format!("{} {what}", app.name));
    if let Some(pc) = real(stand) {
        // Never as it was found, whatever was found: without a profile of its
        // own it would be the browser of whoever sits here.
        let ours = stand.room().apps[0].clone();
        let own = ["--user-data-dir=", "-profile "];
        assert!(own.iter().any(|p| ours.args.starts_with(p)));
        assert_eq!(ours.executable, app.executable);
        return pc.browse(&ours, what);
    }
    let mut room = stand.room();
    if !room.stuck {
        let there = room.apps.iter_mut().find(|a| a.id == app.id).unwrap();
        if there.windows.is_empty() {
            there.windows = vec![(51, 7)]
        }
        let window = there.windows[0];
        shows(&mut room, window)
    }
    true
}
/// One more page is in front in that window.
fn shows(room: &mut Room, window: Window) {
    let all = &mut room.browsers;
    all.pages += 1;
    all.shown.retain(|s| s.0 != window);
    all.shown.push((window, all.pages));
    room.front = Front::at(window, room.browsers.pages)
}
/// Windows hands an address to its own browser. Whether there is one.
pub fn opens(stand: &Stand) -> bool {
    let mut room = stand.room();
    let usual = room.browsers.usual.clone();
    let there = room
        .apps
        .iter()
        .find(|a| Some(&a.executable) == usual.as_ref());
    let Some(window) = there.and_then(|a| a.windows.first().copied()) else {
        return false;
    };
    shows(&mut room, window);
    true
}
pub fn title(stand: &Stand, window: Window) -> Option<String> {
    if let Some(pc) = real(stand) {
        return Some(pc.title(window));
    }
    let room = stand.room();
    let shown = room.browsers.shown.iter().find(|s| s.0 == window);
    let known = room.browsers.tabs.iter().any(|t| t.0 == window);
    (known || shown.is_some()).then(|| format!("page {}", shown.map_or(0, |s| s.1)))
}
pub fn private(
    stand: &Stand,
    window: Window,
    inside: bool,
    terms: &Terms,
) -> Result<bool, hands::Why> {
    match real(stand) {
        Some(pc) => pc.private(window, inside, terms),
        None => {
            let browsers = &stand.room().browsers;
            let is = browsers.private.contains(&window);
            browsers.unclear.map_or(Ok(is), Err)
        }
    }
}
pub fn steer(
    stand: &Stand,
    window: Window,
    what: Steer,
    terms: &Terms,
) -> Result<Steered, hands::Why> {
    if let Some(pc) = real(stand) {
        return pc.steer(window, what, terms);
    }
    stand.note(format!("{what:?} in {}", window.0));
    let turns = matches!(what, Steer::Back | Steer::Forward);
    let browsers = &stand.room().browsers;
    Ok(match turns && browsers.alone {
        true => Steered::Not,
        false if browsers.asks => Steered::Asks,
        false => Steered::Did,
    })
}
pub fn tabs(stand: &Stand, window: Window, terms: &Terms) -> Result<Vec<String>, hands::Why> {
    if let Some(pc) = real(stand) {
        return pc.tabs(window, terms);
    }
    let room = stand.room();
    let b = &room.browsers;
    if b.private.contains(&window) {
        return Err(hands::Why::Sealed);
    }
    if b.asleep.contains(&window) && room.front.window != window {
        return Err(hands::Why::Asleep);
    }
    let all = b.tabs.iter().find(|t| t.0 == window);
    let (_, all, _) = all.ok_or(hands::Why::Unreadable)?;
    Ok(all.iter().map(|t| t.to_string()).collect())
}
pub fn close_tab(
    stand: &Stand,
    window: Window,
    name: Option<&str>,
    terms: &Terms,
) -> Result<Closed, hands::Why> {
    if let Some(pc) = real(stand) {
        return pc.close_tab(window, name, terms);
    }
    let mut room = stand.room();
    let asks = room.browsers.asks;
    let waits = std::mem::replace(&mut room.browsers.waits, asks);
    let all = room.browsers.tabs.iter_mut().find(|t| t.0 == window);
    let (_, all, now) = all.ok_or(hands::Why::Sealed)?;
    let at = match name {
        None => *now,
        Some(name) => match all.iter().position(|t| *t == name) {
            Some(at) => at,
            None => return Ok(Closed::Missing),
        },
    };
    if asks {
        *now = at;
        return Ok(Closed::Asks((!waits).then(|| all[at].into())));
    }
    let gone = all.remove(at);
    *now = at.min(all.len().saturating_sub(1));
    room.log.push(format!("close {gone} in {}", window.0));
    Ok(Closed::Gone(gone.into()))
}
pub fn tab(stand: &Stand, window: Window, to: &To, terms: &Terms) -> Result<Tab, hands::Why> {
    if let Some(pc) = real(stand) {
        return pc.tab(window, to, terms);
    }
    let mut room = stand.room();
    let all = &mut room.browsers.tabs;
    let Some((_, tabs, now)) = all.iter_mut().find(|(w, ..)| *w == window) else {
        return Err(hands::Why::Sealed);
    };
    let at = match to {
        To::Next => (*now + 1) % tabs.len(),
        To::Previous => (*now + tabs.len() - 1) % tabs.len(),
        To::Named(name) => match tabs.iter().position(|t| t == name) {
            Some(at) => at,
            None => return Ok(Tab::Missing),
        },
    };
    let name = tabs[at].to_owned();
    if at == std::mem::replace(now, at) {
        return Ok(Tab::Already(name));
    }
    room.log.push(format!("tab {name} in {}", window.0));
    Ok(Tab::Chosen(name))
}
pub fn first(
    stand: &Stand,
    window: Window,
    address: &str,
    mark: &str,
    terms: &Terms,
) -> Result<First, hands::Why> {
    if let Some(pc) = real(stand) {
        return pc.first(window, address, mark, terms);
    }
    stand.note(format!("first {mark} of {address} in {}", window.0));
    stand
        .room()
        .browsers
        .first
        .clone()
        .ok_or(hands::Why::Sealed)
}

/// Chrome is the one Windows opens links with. Both have a window.
fn pc() -> (Stand, App) {
    let stand = Stand::new();
    {
        let mut room = stand.room();
        for (name, exe, window) in [
            ("Google Chrome", "chrome", CHROME),
            ("Vivaldi", "vivaldi", VIVALDI),
        ] {
            room.apps.push(discovery::Application {
                id: name.into(),
                name: name.into(),
                target: format!(r"C:\Apps\{exe}.exe"),
                executable: format!(r"c:\apps\{exe}.exe"),
                source: "Start Menu",
                windows: vec![window],
                ..Default::default()
            })
        }
        room.browsers = Browsers {
            usual: Some(r"c:\apps\chrome.exe".into()),
            tabs: vec![
                (CHROME, vec!["Inbox", "Weather"], 0),
                (VIVALDI, vec!["News", "Cats - YouTube", "YouTube Studio"], 0),
            ],
            first: Some(First::Opened {
                name: "Big Buck Bunny".into(),
                seen: true,
            }),
            ..Default::default()
        };
    }
    let app = shell(&stand);
    (stand, app)
}
/// As if this window had been in front when Ask began.
fn from(app: &mut App, stand: &Stand, window: Window) {
    stand.room().front = Front::at(window, 0);
    app.voice_target = Some(WindowIdentity {
        hwnd: window.0 as isize,
        pid: window.1,
        birth: 0,
        process: String::new(),
        elevated: false,
        focus_target: None,
    })
}
fn on(browser: Option<&str>, what: Web) -> Act {
    Act::Web {
        browser: browser.map(str::to_owned),
        what,
    }
}
fn search(site: Option<&str>, text: &str, first: bool) -> Web {
    Web::Search {
        site: site.map(str::to_owned),
        text: text.into(),
        first,
    }
}
const BUNNY: &str = "https://www.youtube.com/results?search_query=big%20buck%20bunny";

#[test]
fn a_video_is_opened_in_the_browser_that_is_in_front() {
    let (stand, mut app) = pc();
    from(&mut app, &stand, VIVALDI);
    let bunny = search(Some("YouTube"), "big buck bunny", true);
    let came = ask(&mut app, &[on(None, bunny.clone())]);
    assert_eq!(says(&came[0]), "Opened “Big Buck Bunny” on YouTube");
    assert!(matches!(came[0], Outcome::Done { .. }));
    assert_eq!(
        stand.log(),
        [
            format!("Vivaldi {BUNNY}"),
            format!("first /watch?v= of {BUNNY} in 21"),
        ]
    );
    // From anywhere else it is the one of Windows, or the one that is named.
    from(&mut app, &stand, (1, 7));
    ask(&mut app, &[on(None, bunny.clone())]);
    assert_eq!(stand.log()[0], format!("open {BUNNY}"));
    ask(&mut app, &[on(Some("Vivaldi"), bunny.clone())]);
    assert_eq!(stand.log()[0], format!("Vivaldi {BUNNY}"));
    let came = ask(&mut app, &[on(Some("Discord"), bunny.clone())]);
    assert_eq!(says(&came[0]), "Discord isn’t a browser");
    assert!(stand.log().is_empty());

    // What did not work is said, and the results are there all the same.
    for (first, end) in [
        (Some(First::NoPage), ", but the results didn’t load in time"),
        (Some(First::NoResult), ", but found no result to open"),
        (None, ", but couldn’t open the first result"),
    ] {
        stand.room().browsers.first = first;
        let came = ask(&mut app, &[on(Some("Vivaldi"), bunny.clone())]);
        assert!(matches!(came[0], Outcome::Unseen { .. }), "{came:?}");
        let says = says(&came[0]);
        assert_eq!(says, format!("Searched YouTube for “big buck bunny”{end}"));
    }
    stand.log();
    // Nothing of a window is read where the person does not want that.
    app.bar.prefs.ask_inside_apps = Consent::Refused;
    let came = ask(&mut app, &[on(Some("Vivaldi"), bunny)]);
    assert!(says(&came[0]).contains("“Work inside apps”"), "{came:?}");
    assert_eq!(stand.log(), [format!("Vivaldi {BUNNY}")]);
}
#[test]
fn a_search_goes_to_its_site_or_to_the_engine_of_the_browser() {
    let (stand, mut app) = pc();
    from(&mut app, &stand, VIVALDI);
    for (site, text, goes) in [
        (
            Some("reddit"),
            "cats & dogs",
            "Vivaldi https://www.reddit.com/search/?q=cats%20%26%20dogs",
        ),
        (
            Some("allrecipes.com"),
            "cake",
            "Vivaldi \"? site:allrecipes.com cake\"",
        ),
        // Nothing gets out of the quotes that it stands in.
        (
            None,
            "a\" --load-extension=C:\\x \"b\\",
            "Vivaldi \"? a --load-extension=C: x b\"",
        ),
    ] {
        let came = ask(&mut app, &[on(None, search(site, text, false))]);
        assert!(matches!(came[0], Outcome::Done { .. }), "{came:?}");
        assert_eq!(stand.log(), [goes]);
    }
    // Of a site whose results are not known all of them are shown.
    let came = ask(&mut app, &[on(None, search(Some("reddit"), "cats", true))]);
    assert!(says(&came[0]).starts_with("Searched Reddit for “cats”, but"));
    assert!(matches!(came[0], Outcome::Unseen { .. }));
    // One that takes no words when it starts gets them as an address.
    stand.room().apps.iter_mut().for_each(|a| {
        a.executable = a.executable.replace("vivaldi", "opera");
    });
    app.bar.inventory.apps = stand.room().apps.clone();
    stand.log();
    ask(&mut app, &[on(None, search(None, "cats", false))]);
    assert_eq!(
        stand.log(),
        ["Vivaldi https://www.google.com/search?q=cats"]
    );
}
#[test]
fn a_site_opens_where_the_person_is() {
    let (stand, mut app) = pc();
    let link = Act::Link {
        to: "youtube".into(),
    };
    from(&mut app, &stand, VIVALDI);
    let came = ask(&mut app, std::slice::from_ref(&link));
    assert_eq!(says(&came[0]), "youtube.com is open");
    assert_eq!(stand.log(), ["Vivaldi https://www.youtube.com"]);
    from(&mut app, &stand, (1, 7));
    ask(&mut app, std::slice::from_ref(&link));
    assert_eq!(stand.log()[0], "open https://www.youtube.com");
    let came = ask(
        &mut app,
        &[on(Some("Vivaldi"), Web::Open("youtube".into()))],
    );
    assert_eq!(says(&came[0]), "YouTube is open in Vivaldi");
    assert_eq!(stand.log(), ["Vivaldi https://www.youtube.com"]);
}
/// What was said, or the answers to choose from, and what was done for it.
fn told(app: &mut App, stand: &Stand, browser: Option<&str>, what: Web) -> (String, String) {
    let came = ask(app, &[on(browser, what)]).remove(0);
    let told = match &came {
        Outcome::Which { answers, .. } => answers.join(" / "),
        other => says(other).to_owned(),
    };
    (told, stand.log().join(", "))
}
fn yes(says: &str, did: &str) -> (String, String) {
    (says.to_owned(), did.to_owned())
}
fn close(name: &str) -> Web {
    Web::CloseTab(Some(name.into()))
}
#[test]
fn tabs_are_found_opened_and_closed() {
    let (stand, mut app) = pc();
    from(&mut app, &stand, VIVALDI);
    let mut tell = |what: Web| told(&mut app, &stand, None, what);
    assert_eq!(tell(Web::NewTab), yes("Opened a new tab", "NewTab in 21"));
    assert_eq!(tell(Web::Tab("news".into())), yes("Switched to “News”", ""));
    let next = "tab Cats - YouTube in 21";
    assert_eq!(
        tell(Web::NextTab),
        yes("Switched to “Cats - YouTube”", next)
    );
    let both = "Cats - YouTube / YouTube Studio";
    assert_eq!(tell(Web::Tab("youtube".into())), yes(both, ""));
    assert_eq!(tell(close("youtube")), yes(both, ""));
    // A part of a word does to look at one, and not to end it.
    assert_eq!(tell(Web::Tab("tube".into())), yes(both, ""));
    let no = "Couldn’t find a tab called “tube”";
    assert_eq!(tell(close("tube")), yes(no, ""));
    assert_eq!(
        tell(close("studio")),
        yes("Closed “YouTube Studio”", "close YouTube Studio in 21")
    );
    // The one in sight is told by its name.
    let gone = "close Cats - YouTube in 21";
    assert_eq!(
        tell(Web::CloseTab(None)),
        yes("Closed “Cats - YouTube”", gone)
    );
    // A site that no tab has is opened in a new one, and nothing else is. An
    // address was seen by nobody.
    let opened = "Vivaldi https://www.reddit.com";
    assert_eq!(
        tell(Web::Tab("reddit".into())),
        yes("Reddit is open in Vivaldi", opened)
    );
    for name in ["my thesis", "evil.example.com/a?q=secret", "example.com"] {
        let no = format!("Couldn’t find a tab called “{name}”");
        assert_eq!(tell(Web::Tab(name.into())), yes(&no, ""));
        assert_eq!(tell(close(name)), yes(&no, ""));
    }
    let no = "Couldn’t find a tab called “reddit”";
    assert_eq!(tell(close("reddit")), yes(no, ""));
    assert_eq!(tell(Web::Back), yes("Went back a page", "Back in 21"));
    stand.room().browsers.alone = true;
    let no = "There’s no page to go back to";
    assert_eq!(tell(Web::Back), yes(no, "Back in 21"));
}
#[test]
fn a_tab_is_looked_for_in_every_window() {
    let (stand, mut app) = pc();
    let second = (22, 7);
    {
        let mut room = stand.room();
        let mut chrome = room.apps.iter_mut();
        let chrome = chrome.find(|a| a.name == "Google Chrome");
        chrome.unwrap().windows = vec![CHROME, second];
        room.browsers.tabs = vec![
            (CHROME, vec!["Inbox", "Cats - YouTube", "Untitled"], 0),
            (second, vec!["Work", "My upload - YouTube", "Untitled"], 0),
        ];
        app.bar.inventory.apps = room.apps.clone();
    }
    from(&mut app, &stand, CHROME);
    let mut tell = |what: Web| told(&mut app, &stand, None, what);
    let both = "Cats - YouTube / My upload - YouTube";
    assert_eq!(tell(close("youtube")), yes(both, ""));
    // Its window comes to the front first, so that they see what goes.
    let gone = "forward 22, close My upload - YouTube in 22";
    assert_eq!(
        tell(close("my upload")),
        yes("Closed “My upload - YouTube”", gone)
    );
    let (says, did) = tell(close("untitled"));
    assert!(says.starts_with("More than one tab is called “Untitled”"));
    assert_eq!(did, "");
    // To look at, one is as good as the other.
    let came = tell(Web::Tab("untitled".into()));
    assert_eq!(came.0, "Switched to “Untitled”");

    // One that is minimized is read once it can be seen.
    stand.room().browsers.asleep = vec![second];
    from(&mut app, &stand, CHROME);
    let came = told(&mut app, &stand, None, Web::Tab("work".into()));
    assert_eq!(came.0, "Switched to “Work”");
    assert!(came.1.starts_with("forward 22"), "{}", came.1);
}
#[test]
fn a_tab_that_is_not_in_sight_is_shown_before_it_goes() {
    let (stand, mut app) = pc();
    from(&mut app, &stand, (1, 7));
    let mut tell = |what: Web| told(&mut app, &stand, Some("Vivaldi"), what);
    let gone = "forward 21, close News in 21";
    assert_eq!(tell(Web::CloseTab(None)), yes("Closed “News”", gone));
    // Its page asks first: it is still there, and that is said.
    stand.room().browsers.asks = true;
    let (says, _) = tell(Web::CloseTab(None));
    assert!(says.starts_with("“Cats - YouTube” is still open"), "{says}");
    for what in [Web::CloseTab(None), Web::Reload] {
        let (says, _) = tell(what);
        assert!(
            says.starts_with("Vivaldi is asking you something first"),
            "{says}"
        );
    }
}
/// The same where nobody can tell what kind of window it is.
#[test]
fn nothing_is_opened_from_a_window_that_may_be_private() {
    for why in [hands::Why::Unclear, hands::Why::Hangs] {
        let (stand, mut app) = pc();
        stand.room().browsers.unclear = Some(why);
        from(&mut app, &stand, CHROME);
        for what in [
            Web::Open("reddit".into()),
            search(None, "cats", false),
            Web::NewTab,
        ] {
            let (said, did) = told(&mut app, &stand, None, what);
            assert_eq!(said, why.says().trim_end_matches('.'));
            assert_eq!(did, "");
        }
    }
}
/// What is said there would come into the history of the normal one.
#[test]
fn nothing_is_opened_from_a_private_window() {
    let (stand, mut app) = pc();
    stand.room().browsers.private = vec![VIVALDI];
    from(&mut app, &stand, VIVALDI);
    let link = Act::Link {
        to: "youtube".into(),
    };
    for act in [
        on(None, Web::Open("youtube".into())),
        on(Some("Vivaldi"), Web::Open("youtube".into())),
        on(None, search(Some("youtube"), "cats", true)),
        on(None, search(None, "cats", false)),
        on(None, Web::NewTab),
        on(None, Web::Tab("youtube".into())),
        on(None, Web::CloseTab(None)),
        on(None, Web::Back),
        link,
    ] {
        let came = ask(&mut app, std::slice::from_ref(&act));
        let says = says(&came[0]);
        assert!(
            says.starts_with("Sable doesn’t work in private windows"),
            "{act:?} {says}"
        );
        assert!(stand.log().is_empty(), "{act:?}");
    }
    // Whoever names another browser wants it there.
    let came = told(
        &mut app,
        &stand,
        Some("Google Chrome"),
        Web::Open("youtube".into()),
    );
    let open = "open https://www.youtube.com";
    assert_eq!(came, yes("YouTube is open in Google Chrome", open));
    // From elsewhere a private one is passed over.
    from(&mut app, &stand, (1, 7));
    let came = told(&mut app, &stand, Some("Vivaldi"), close("news"));
    assert_eq!(came.0, "Sable doesn’t read this window");
}
/// The next song or one more mail changes what is in front as well.
#[test]
fn only_a_change_of_the_browser_says_that_a_page_is_open() {
    for what in [
        Web::Open("youtube".into()),
        search(Some("youtube"), "cats", false),
        search(None, "cats", false),
    ] {
        let (stand, mut app) = pc();
        from(&mut app, &stand, (1, 7));
        stand.room().stuck = true;
        let ticks = {
            let stand = stand.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(60));
                stand.room().front = Front::at((1, 7), 77);
            })
        };
        let came = ask(&mut app, &[on(Some("Vivaldi"), what)]);
        ticks.join().unwrap();
        assert!(matches!(came[0], Outcome::Unseen { .. }), "{came:?}");
    }
}
/// "Close it" is said of the tab that was opened, whatever is in front by now.
#[test]
fn close_it_leaves_other_tabs_alone() {
    let (stand, mut app) = pc();
    from(&mut app, &stand, CHROME);
    let cats = search(Some("youtube"), "cats", false);
    ask(&mut app, &[on(None, cats)]);
    from(&mut app, &stand, VIVALDI);
    let came = close_it(&mut app, &stand, "Vivaldi");
    assert_eq!(came, yes("Couldn’t find a tab called “YouTube”", ""));
}
/// Says "close it", with this in front.
fn close_it(app: &mut App, stand: &Stand, front: &str) -> (String, String) {
    let last = app.acts.last();
    let prefs = Preferences::default();
    let apps = voice::apps::Apps::new(app.bar.inventory.apps.clone(), &[]);
    let cx = voice::understand::Context {
        apps: &apps,
        prefs: &prefs,
        front: Some(front),
        last: last.as_ref(),
    };
    let acts = voice::understand::understand("close it", &cx).unwrap();
    stand.log();
    let came = ask(app, &acts).remove(0);
    (says(&came).to_owned(), stand.log().join(", "))
}
/// After a new tab this once took the window, with all the tabs in it.
#[test]
fn close_it_after_a_step_in_a_browser_takes_one_tab_at_most() {
    for what in [Web::NewTab, Web::NextTab, Web::Back, Web::Reload] {
        let (stand, mut app) = pc();
        from(&mut app, &stand, VIVALDI);
        ask(&mut app, &[on(None, what.clone())]);
        let (says, did) = close_it(&mut app, &stand, "Vivaldi");
        assert!(says.starts_with("Closed “"), "{what:?} {says}");
        assert!(
            did.starts_with("close ") && did.ends_with(" in 21"),
            "{did}"
        );
        // From elsewhere nobody knows which tab they mean by now.
        ask(&mut app, &[on(None, what.clone())]);
        from(&mut app, &stand, (1, 7));
        let told = "Couldn’t tell which tab you meant, so nothing was closed. Switch to it and say “close this tab”";
        assert_eq!(close_it(&mut app, &stand, "Notepad"), yes(told, ""));
    }
    let (stand, mut app) = pc();
    from(&mut app, &stand, VIVALDI);
    ask(&mut app, &[on(None, Web::Tab("news".into()))]);
    from(&mut app, &stand, CHROME);
    let (says, did) = close_it(&mut app, &stand, "Google Chrome");
    assert_eq!(says, "Closed “News”");
    assert!(did.ends_with("close News in 21"), "{did}");
}
/// Which program it is cannot be told before it runs.
#[test]
fn a_browser_from_the_store_is_not_called_something_else() {
    let (stand, mut app) = pc();
    let store = discovery::Application {
        id: "firefox".into(),
        name: "Mozilla Firefox".into(),
        target: "Mozilla.Firefox_n80bbvh6b1yt2!App".into(),
        source: "MSIX",
        ..Default::default()
    };
    stand.room().apps.push(store.clone());
    app.bar.inventory.apps.push(store);
    from(&mut app, &stand, (1, 7));
    let open = Web::Open("reddit".into());
    let came = told(&mut app, &stand, Some("Mozilla Firefox"), open);
    assert_eq!(came, yes("Sable can’t open pages in Mozilla Firefox", ""));
}
#[test]
fn a_browser_that_is_not_open_is_started() {
    let (stand, mut app) = pc();
    for a in &mut stand.room().apps {
        a.windows.clear()
    }
    from(&mut app, &stand, (9, 9));
    let came = ask(&mut app, &[on(None, Web::Reload)]);
    assert_eq!(says(&came[0]), "Couldn’t find an open browser");
    assert!(stand.log().is_empty());
    let came = ask(&mut app, &[on(None, Web::Show)]);
    assert_eq!(says(&came[0]), "Google Chrome is open");
    assert_eq!(stand.log(), ["start Google Chrome"]);
    let came = ask(&mut app, &[on(Some("Vivaldi"), Web::NewTab)]);
    assert_eq!(says(&came[0]), "Vivaldi is open");
}
/// From the words of a person to the page, with the browser of SABLE_BROWSER.
/// It has an empty profile, makes no sound and is on the desktop of the test,
/// so that it is not the one of whoever sits here. Needs the network.
#[test]
#[ignore = "a real browser and the network: set SABLE_BROWSER"]
fn a_real_browser_does_what_it_is_told() {
    crate::stage::run(
        "acts::tests::web::a_real_browser_does_what_it_is_told",
        || {
            hardware::arm();
            let file = std::env::var("SABLE_BROWSER").expect("SABLE_BROWSER is not set");
            let profile =
                std::env::temp_dir().join(format!("sable-browser-{}", std::process::id()));
            let name = match file.rsplit(['/', '\\']).next() {
                Some("vivaldi.exe") => "Vivaldi",
                Some("firefox.exe") => "Mozilla Firefox",
                Some("msedge.exe") => "Microsoft Edge",
                _ => "Google Chrome",
            };
            let browser = discovery::Application {
                id: name.into(),
                name: name.into(),
                executable: file.replace('/', "\\").to_lowercase(),
                target: file.replace('/', "\\"),
                args: crate::stage::browser(&file, &profile).join(" "),
                source: "Start Menu",
                ..Default::default()
            };
            let stand = Stand::default();
            stand.room().apps = vec![browser];
            // Nothing else is there to open an address with.
            stand.room().browsers.real = Some(Arc::new(Windows {
                players: Default::default(),
                line: None,
            }));
            // A test waits only a moment for a program that starts.
            let mut all = stand.room().apps.clone();
            let window = |all: &[discovery::Application]| {
                let mut there = all.iter().filter(|a| a.executable == all[0].executable);
                there.find_map(|a| a.windows.first().copied())
            };
            assert!(stand.browse(&all[0], "about:blank"));
            let end = Instant::now() + Duration::from_secs(40);
            while window(&all).is_none() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(200));
                stand.windows(&mut all);
            }
            std::thread::sleep(Duration::from_secs(2));
            let prefs = Preferences::default();
            let before = std::cell::RefCell::new(None);
            let tell = |said: &str| {
                let here = inside::inside_of(&stand);
                let acts = {
                    let last = before.borrow();
                    let cx = voice::understand::Context {
                        apps: here.known(),
                        prefs: &prefs,
                        front: Some(name),
                        last: last.as_ref(),
                    };
                    voice::understand::understand(said, &cx).expect(said)
                };
                *before.borrow_mut() = Some(voice::understand::Last {
                    app: Some(name.into()),
                    ..voice::understand::Last::of(&acts[0])
                });
                let start = Instant::now();
                let came = work::work(&here, &acts[0]);
                println!(
                    "“{said}”: {:?}, {} ms",
                    came.outcome,
                    start.elapsed().as_millis()
                );
                assert_eq!(acts.len(), 1, "{acts:?}");
                std::thread::sleep(Duration::from_secs(3));
                let mut all = stand.room().apps.clone();
                stand.windows(&mut all);
                println!(
                    "    {:?}",
                    real(&stand).unwrap().title(window(&all).unwrap())
                );
                came.outcome
            };
            let last = format!("in {name}");
            let video = tell(&format!(
                "Open up a YouTube tab and search for big buck bunny and pull it up \
                 in my current {name} browser that's open"
            ));
            assert!(says(&video).starts_with("Opened “"), "{video:?}");
            let page = tell(&format!("Open example.com {last}"));
            assert!(says(&page).contains("example.com"), "{page:?}");
            let back = tell(&format!("Switch to the bunny tab {last}"));
            assert!(says(&back).starts_with("Switched to “"), "{back:?}");
            let back = tell(&format!("Go back a page {last}"));
            assert_eq!(says(&back), "Went back a page");
            let web = tell(&format!("Search for big buck bunny {last}"));
            assert!(says(&web).contains("the web for"), "{web:?}");
            let new = tell(&format!("Switch to the Wikipedia tab {last}"));
            assert!(says(&new).contains("Wikipedia"), "{new:?}");
            let gone = tell(&format!("Close this tab {last}"));
            assert!(says(&gone).starts_with("Closed “Wikipedia"), "{gone:?}");
            // Not the one with what a search engine has of it.
            let gone = tell(&format!("Close the bunny YouTube tab {last}"));
            let says_so = match name {
                // There it may keep the name of the film after going back.
                "Mozilla Firefox" => says(&gone).to_lowercase().contains("big buck bunny"),
                _ => says(&gone) == "Closed “big buck bunny - YouTube”",
            };
            assert!(says_so, "{gone:?}");
            // "It" is the new tab, and the window with the others stays.
            let new = tell(&format!("Open a new tab {last}"));
            assert_eq!(says(&new), "Opened a new tab");
            let gone = tell("Close it");
            assert!(says(&gone).starts_with("Closed “"), "{gone:?}");
            let mut all = stand.room().apps.clone();
            stand.windows(&mut all);
            assert!(window(&all).is_some());
        },
    );
}
