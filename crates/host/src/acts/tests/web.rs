//! What Ask does in a browser, with two of them on the stand-in PC.
use super::*;
use hands::browser::{First, Steer, Tab, To};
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
        assert!(ours.args.contains("--user-data-dir=") && ours.executable == app.executable);
        return pc.browse(&ours, what);
    }
    let mut room = stand.room();
    if !room.stuck {
        let there = room.apps.iter_mut().find(|a| a.id == app.id).unwrap();
        if there.windows.is_empty() {
            there.windows = vec![(51, 7)]
        }
        let window = there.windows[0];
        room.browsers.pages += 1;
        room.front = Front::at(window, room.browsers.pages)
    }
    true
}
pub fn steer(
    stand: &Stand,
    window: Window,
    what: Steer,
    terms: &Terms,
) -> Result<bool, hands::Why> {
    if let Some(pc) = real(stand) {
        return pc.steer(window, what, terms);
    }
    stand.note(format!("{what:?} in {}", window.0));
    let turns = matches!(what, Steer::Back | Steer::Forward);
    Ok(!(turns && stand.room().browsers.alone))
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
        To::Named(name) => {
            let has = |t: &&&str| t.to_lowercase().contains(&name.to_lowercase());
            let found: Vec<&&str> = tabs.iter().filter(has).collect();
            match found.as_slice() {
                [] => return Ok(Tab::Missing),
                [one] => tabs.iter().position(|t| t == *one).unwrap(),
                many => return Ok(Tab::Several(many.iter().map(|t| t.to_string()).collect())),
            }
        }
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
                (VIVALDI, vec!["News", "YouTube", "YouTube Studio"], 0),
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
#[test]
fn tabs_are_found_opened_and_closed() {
    let (stand, mut app) = pc();
    from(&mut app, &stand, VIVALDI);
    let mut tell = |what: Web| {
        let came = ask(&mut app, &[on(None, what)]).remove(0);
        let told = match &came {
            Outcome::Which { answers, .. } => answers.join(" / "),
            other => says(other).to_owned(),
        };
        (told, stand.log().join(", "))
    };
    let yes = |says: &str, did: &str| (says.to_owned(), did.to_owned());
    assert_eq!(tell(Web::NewTab), yes("Opened a new tab", "NewTab in 21"));
    assert_eq!(tell(Web::Tab("news".into())), yes("Switched to “News”", ""));
    assert_eq!(
        tell(Web::NextTab),
        yes("Switched to “YouTube”", "tab YouTube in 21")
    );
    assert_eq!(
        tell(Web::CloseTab(None)),
        yes("Closed the tab", "CloseTab in 21")
    );
    assert_eq!(
        tell(Web::Tab("youtube".into())),
        yes("YouTube / YouTube Studio", "")
    );
    assert_eq!(
        tell(Web::CloseTab(Some("studio".into()))),
        yes(
            "Closed “YouTube Studio”",
            "tab YouTube Studio in 21, CloseTab in 21"
        )
    );
    // A site that no tab has is opened in a new one, and nothing else is.
    assert_eq!(
        tell(Web::Tab("reddit".into())),
        yes(
            "Reddit is open in Vivaldi",
            "Vivaldi https://www.reddit.com"
        )
    );
    assert_eq!(
        tell(Web::Tab("my thesis".into())),
        yes("No open tab is called “my thesis”", "")
    );
    assert_eq!(
        tell(Web::CloseTab(Some("reddit".into()))),
        yes("No open tab is called “reddit”", "")
    );
    assert_eq!(tell(Web::Back), yes("Went back a page", "Back in 21"));
    stand.room().browsers.alone = true;
    assert_eq!(
        tell(Web::Back),
        yes("There’s no page to go back to", "Back in 21")
    );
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
            let name = match file.contains("vivaldi") {
                true => "Vivaldi",
                false => "Google Chrome",
            };
            let browser = discovery::Application {
                id: name.into(),
                name: name.into(),
                executable: file.replace('/', "\\").to_lowercase(),
                target: file.replace('/', "\\"),
                args: format!(
                    "--user-data-dir={} --no-first-run --no-default-browser-check \
                     --mute-audio --disable-sync",
                    profile.display()
                ),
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
            let tell = |said: &str| {
                let here = inside::inside_of(&stand);
                let acts = {
                    let cx = voice::understand::Context {
                        apps: here.known(),
                        prefs: &prefs,
                        front: Some(name),
                        last: None,
                    };
                    voice::understand::understand(said, &cx).expect(said)
                };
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
            assert_eq!(says(&gone), "Closed the tab");
        },
    );
}
