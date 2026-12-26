use super::*;
use crate::understand::tests::pc;

fn hear(said: &str, front: &str, last: Option<&Last>) -> Option<Vec<Act>> {
    let prefs = Preferences::default();
    understand(
        said,
        &Context {
            apps: &pc(),
            prefs: &prefs,
            front: Some(front),
            last,
        },
    )
}
fn on(browser: &str, what: Web) -> Act {
    Act::Web {
        browser: (!browser.is_empty()).then(|| browser.to_owned()),
        what,
    }
}
fn search(browser: &str, site: &str, text: &str, first: bool) -> Act {
    on(
        browser,
        Web::Search {
            site: (!site.is_empty()).then(|| site.to_owned()),
            text: text.to_owned(),
            first,
        },
    )
}
fn opens(browser: &str, site: &str) -> Act {
    on(browser, Web::Open(links::named(site).unwrap()))
}

/// Each sentence, and what it does. The lists are of what people say to a
/// browser, the first of them by the person who found that it did not work.
fn held(all: Vec<(&str, Vec<Act>)>) {
    let mut wrong = vec![];
    for (said, acts) in all {
        let got = hear(said, "Discord", None);
        if got.as_ref() != Some(&acts) {
            wrong.push(format!("{said}\n    wanted {acts:?}\n    got    {got:?}"))
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_video_is_searched_for_and_opened() {
    let yes = |browser: &str, text: &str| vec![search(browser, "YouTube", text, true)];
    let all = |browser: &str, text: &str| vec![search(browser, "YouTube", text, false)];
    held(vec![
        (
            "Open up a YouTube tab and search for big buck bunny and pull it up in my current Vivaldi browser that's open",
            yes("Vivaldi", "big buck bunny"),
        ),
        (
            "open up a YouTube tab, search for funny cat videos and pull it up in my Vivaldi browser",
            yes("Vivaldi", "funny cat videos"),
        ),
        (
            "In my Vivaldi browser, open a new YouTube tab and look up how to tie a tie",
            all("Vivaldi", "how to tie a tie"),
        ),
        (
            "Open YouTube and search for lofi beats",
            all("", "lofi beats"),
        ),
        (
            "Can you open YouTube in Vivaldi and play lofi beats for me",
            yes("Vivaldi", "lofi beats"),
        ),
        (
            "go to youtube search for lofi beats and play the first one",
            yes("", "lofi beats"),
        ),
        (
            "Open Vivaldi, go to YouTube and search for lofi beats",
            all("Vivaldi", "lofi beats"),
        ),
        ("Search YouTube for lofi beats", all("", "lofi beats")),
        ("Search for lofi beats on YouTube", all("", "lofi beats")),
        (
            "Search up lofi beats on YouTube in Chrome",
            all("Google Chrome", "lofi beats"),
        ),
        (
            "Look up a tutorial on how to use Excel on YouTube",
            all("", "a tutorial on how to use Excel"),
        ),
        ("Play lofi beats on YouTube", yes("", "lofi beats")),
        (
            "Play Blinding Lights by The Weeknd on YouTube",
            yes("", "Blinding Lights by The Weeknd"),
        ),
        ("Watch the Dune trailer on YouTube", yes("", "the Dune trailer")),
        ("Pull up a YouTube video about black holes", yes("", "black holes")),
        ("pull up a video on youtube about black holes", yes("", "black holes")),
        ("Pull up YouTube videos about black holes", all("", "black holes")),
        ("Put on some cat videos on YouTube", yes("", "some cat videos")),
        ("Find me a YouTube video about black holes", all("", "black holes")),
        (
            "Find a video about black holes on YouTube and play it",
            yes("", "black holes"),
        ),
        (
            "Search YouTube for salt and pepper shakers",
            all("", "salt and pepper shakers"),
        ),
        (
            "Search YouTube for how to open and close a door",
            all("", "how to open and close a door"),
        ),
        (
            "Could you pull up \"Big Buck Bunny\" on YouTube please",
            yes("", "Big Buck Bunny"),
        ),
        (
            "on YouTube, search for wait no that's my car",
            all("", "wait no that's my car"),
        ),
    ]);
}
#[test]
fn any_site_is_opened_and_searched() {
    let find = |browser: &str, site: &str, text: &str| vec![search(browser, site, text, false)];
    held(vec![
        (
            "Search Reddit for keyboards",
            find("", "Reddit", "keyboards"),
        ),
        (
            "Open Amazon in Chrome and look for a desk lamp",
            find("Google Chrome", "Amazon", "a desk lamp"),
        ),
        (
            "Google black holes in a new tab",
            find("", "Google", "black holes"),
        ),
        (
            "Search Google for black holes",
            find("", "Google", "black holes"),
        ),
        (
            "Look for running shoes on ebay in a new tab",
            find("", "eBay", "running shoes"),
        ),
        (
            "Search allrecipes.com for banana bread",
            find("", "allrecipes.com", "banana bread"),
        ),
        (
            "Search for banana bread in my browser",
            find("", "", "banana bread"),
        ),
        (
            "Search for banana bread in Vivaldi",
            find("Vivaldi", "", "banana bread"),
        ),
        (
            "Open a new tab and search for banana bread",
            find("", "", "banana bread"),
        ),
        (
            "Open YouTube in Chrome",
            vec![opens("Google Chrome", "youtube")],
        ),
        ("Open up a YouTube tab", vec![opens("", "youtube")]),
        (
            "Open a new tab with Reddit in Vivaldi",
            vec![opens("Vivaldi", "reddit")],
        ),
        (
            "Open a new tab and go to reddit.com/r/rust",
            vec![opens("", "reddit.com/r/rust")],
        ),
        (
            "Open Chrome and go to github.com",
            vec![opens("Google Chrome", "github.com")],
        ),
        // Without a word about where it is a link like any other.
        (
            "Open YouTube",
            vec![Act::Link {
                to: "https://www.youtube.com".into(),
            }],
        ),
    ]);
}
#[test]
fn tabs_and_pages_are_worked() {
    let tab = |what: Web| vec![on("", what)];
    let chrome = |what: Web| vec![on("Google Chrome", what)];
    // What says by itself that it is about a browser, wherever they are.
    held(vec![
        ("Open a new tab", tab(Web::NewTab)),
        ("New tab", tab(Web::NewTab)),
        ("Open a new tab in Chrome", chrome(Web::NewTab)),
        ("Open my browser", tab(Web::Show)),
        ("Close this tab in Chrome", chrome(Web::CloseTab(None))),
        ("Reload this page in Chrome", chrome(Web::Reload)),
        (
            "Close the YouTube tab",
            tab(Web::CloseTab(Some("YouTube".into()))),
        ),
        ("Switch to the YouTube tab", tab(Web::Tab("YouTube".into()))),
        (
            "Go back to my email tab in Vivaldi",
            vec![on("Vivaldi", Web::Tab("email".into()))],
        ),
    ]);
    // The rest is said of other programs as well.
    let bare = vec![
        ("Close this tab", Web::CloseTab(None)),
        ("Close the tab", Web::CloseTab(None)),
        ("Close the recipe tab", Web::CloseTab(Some("recipe".into()))),
        ("Go to the tab with the recipe", Web::Tab("recipe".into())),
        ("Next tab", Web::NextTab),
        ("Switch to the next tab", Web::NextTab),
        ("Go to the previous tab", Web::PreviousTab),
        ("Go back a page", Web::Back),
        ("Go back", Web::Back),
        ("Go forward", Web::Forward),
        ("Refresh the page", Web::Reload),
        ("Refresh", Web::Reload),
    ];
    for (said, what) in bare {
        assert_eq!(hear(said, "Vivaldi", None), Some(tab(what)), "{said}");
        for front in ["Discord", "Notepad", "Steam"] {
            assert_eq!(hear(said, front, None), None, "{said} in {front}");
        }
    }
    assert_eq!(hear("Open a new tab", "Notepad", None), None);
}
#[test]
fn several_things_with_a_browser_among_them() {
    let half = Act::Level {
        of: Of::Pc,
        to: Level::To(50),
    };
    let open = |app: &str| Act::Open { app: app.into() };
    held(vec![
        (
            "Search YouTube for lofi beats and set the volume to 50",
            vec![search("", "YouTube", "lofi beats", false), half.clone()],
        ),
        (
            "Search YouTube for lofi beats, play the first one and set the volume to 50",
            vec![search("", "YouTube", "lofi beats", true), half.clone()],
        ),
        (
            "Set the volume to 50 and search YouTube for lofi and jazz",
            vec![half.clone(), search("", "YouTube", "lofi and jazz", false)],
        ),
        (
            "Open Discord, then open a YouTube tab and search for lofi beats",
            vec![open("Discord"), search("", "YouTube", "lofi beats", false)],
        ),
        (
            "Search YouTube for lofi beats and search Amazon for a desk lamp",
            vec![
                search("", "YouTube", "lofi beats", false),
                search("", "Amazon", "a desk lamp", false),
            ],
        ),
        (
            "Open YouTube and Reddit",
            ["https://www.youtube.com", "https://www.reddit.com"]
                .map(|to| Act::Link { to: to.into() })
                .to_vec(),
        ),
        (
            "Open Chrome and Discord",
            vec![open("Google Chrome"), open("Discord")],
        ),
    ]);
}
#[test]
fn what_goes_on_from_a_search() {
    let last = Last::of(&search("Vivaldi", "YouTube", "lofi", false));
    let hear = |said| hear(said, "Notepad", Some(&last));
    for said in ["Play the first one", "Pull it up", "open the first video"] {
        let first = search("Vivaldi", "YouTube", "lofi", true);
        assert_eq!(hear(said), Some(vec![first]), "{said}");
    }
    let close = on("Vivaldi", Web::CloseTab(Some("YouTube".into())));
    assert_eq!(hear("Close it"), Some(vec![close]));
}
/// "It" is the tab that was opened, in the browser it was opened in, and no
/// other that is in front by now.
#[test]
fn close_it_is_said_of_the_tab_that_was_opened() {
    let after = |act: Act, app: &str, said: &str| {
        let last = Last {
            app: (!app.is_empty()).then(|| app.into()),
            ..Last::of(&act)
        };
        hear(said, "Vivaldi", Some(&last))
    };
    let close = |app: &str, name: &str| Some(vec![on(app, Web::CloseTab(Some(name.into())))]);
    let web = |text: &str| search("", "", text, false);
    for (act, name) in [
        (search("", "YouTube", "cats", false), "YouTube"),
        (search("", "youtube.com", "cats", true), "YouTube"),
        (on("", Web::Open("reddit".into())), "Reddit"),
        (web("heat pumps"), "heat pumps"),
    ] {
        let came = after(act, "Google Chrome", "close it");
        assert_eq!(came, close("Google Chrome", name));
    }
    // The first result too comes in the browser that has the results.
    let came = after(web("cats"), "Google Chrome", "open the first one");
    assert_eq!(came, Some(vec![search("Google Chrome", "", "cats", true)]));
}
/// "Close it" was once read as the whole window after a new tab, with every
/// tab in it. It is one tab at most, whatever was done before.
#[test]
fn close_it_never_takes_the_whole_browser() {
    let named = |name: &str| Web::CloseTab(Some(name.into()));
    let said = [
        "close it",
        "close that",
        "close it again",
        "close that one",
        "quit it",
        "exit it",
        "close out of it",
        "close it completely",
    ];
    for (last, name) in [
        (Web::NewTab, None),
        (Web::Show, None),
        (Web::NextTab, None),
        (Web::PreviousTab, None),
        (Web::Back, None),
        (Web::Forward, None),
        (Web::Reload, None),
        (Web::CloseTab(None), None),
        (Web::CloseTab(Some("Inbox".into())), None),
        (Web::Tab("Inbox".into()), Some("Inbox")),
        (Web::Open("reddit".into()), Some("Reddit")),
        (Web::Open("example.org/a/b".into()), Some("example.org")),
    ] {
        for app in ["Google Chrome", ""] {
            let last = Last {
                app: (!app.is_empty()).then(|| app.into()),
                ..Last::of(&on(app, last.clone()))
            };
            // Without the browser that did it only this says what it is about.
            let said = if app.is_empty() {
                &said[..1]
            } else {
                &said[..]
            };
            for said in said {
                // In front of it that is the tab they see.
                let came = hear(said, "Google Chrome", Some(&last));
                let one = name.map_or(Web::CloseTab(None), named);
                assert_eq!(came, Some(vec![on(app, one)]), "{said} after {last:?}");
                // And elsewhere nobody knows which one is in front by now.
                let came = hear(said, "Notepad", Some(&last));
                let none = name.map_or(Web::WhichTab, named);
                assert_eq!(came, Some(vec![on(app, none)]), "{said} after {last:?}");
            }
        }
        let last = Last::of(&on("Google Chrome", last));
        let came = hear("close this", "Google Chrome", Some(&last));
        assert_eq!(came, Some(vec![on("", Web::CloseTab(None))]));
    }
    // With nothing done before.
    for said in ["close it", "close this"] {
        let came = hear(said, "Google Chrome", None);
        assert_eq!(came, Some(vec![on("", Web::CloseTab(None))]), "{said}");
        let came = hear(said, "Notepad", None);
        assert_eq!(came, Some(vec![Act::Close { app: None }]), "{said}");
    }
    // Who says the window or its name means all of it, and so does who has
    // just opened the browser.
    let window = Some(vec![Act::Close { app: None }]);
    assert_eq!(hear("close this window", "Google Chrome", None), window);
    let chrome = Some("Google Chrome".to_owned());
    let whole = Some(vec![Act::Close { app: chrome }]);
    let tab = Last::of(&on("Google Chrome", Web::NewTab));
    assert_eq!(hear("close Chrome", "Google Chrome", Some(&tab)), whole);
    let opened = Last::of(&Act::Open {
        app: "Google Chrome".into(),
    });
    assert_eq!(hear("close it", "Google Chrome", Some(&opened)), whole);
}
/// The other words for an end point at the same. What is turned off can be the
/// video too, and nobody knows that here.
#[test]
fn to_get_rid_of_it_takes_no_browser_either() {
    let video = Web::Search {
        site: Some("youtube".into()),
        text: "cats".into(),
        first: true,
    };
    for (last, name) in [
        (Web::NewTab, None),
        (Web::Back, None),
        (Web::Tab("Inbox".into()), Some("Inbox")),
        (video, Some("YouTube")),
    ] {
        let last = Last::of(&on("Google Chrome", last));
        for front in ["Google Chrome", "Notepad"] {
            for said in [
                "get rid of it",
                "get rid of that",
                "get rid of this one",
                "shut it down",
                "shut that down",
            ] {
                let tab = match (name, front) {
                    (Some(name), _) => Web::CloseTab(Some(name.into())),
                    (None, "Notepad") => Web::WhichTab,
                    (None, _) => Web::CloseTab(None),
                };
                let came = hear(said, front, Some(&last));
                assert_eq!(came, Some(vec![on("Google Chrome", tab)]), "{said}");
            }
            for said in [
                "turn it off",
                "turn that off",
                "switch it off",
                "shut it off",
                "turn this one off",
            ] {
                assert_eq!(hear(said, front, Some(&last)), None, "{said} {last:?}");
            }
        }
    }
    // By its name it is all of it.
    let tab = Last::of(&on("Google Chrome", Web::NewTab));
    let quit = Act::Quit {
        app: Some("Google Chrome".into()),
        force: false,
    };
    let came = hear("get rid of Chrome", "Google Chrome", Some(&tab));
    assert_eq!(came, Some(vec![quit]));
}
/// Words that say which tab by its place or its age are no name: "new" is in
/// the name of many a tab.
#[test]
fn a_place_is_no_name_of_a_tab() {
    for said in [
        "close the last tab",
        "close the first tab",
        "close the second tab",
        "close the other tab",
        "close the next tab",
        "close the previous tab",
        "close the new tab",
        "close the old tab",
        "close another tab",
        "close the tab on the right",
        "close the empty tab",
        "close the right tab",
        "close the tab for me",
        "close all the other tabs",
    ] {
        let got = hear(said, "Google Chrome", None);
        let named = |a: &Act| {
            matches!(
                a,
                Act::Web {
                    what: Web::CloseTab(Some(_)),
                    ..
                }
            )
        };
        assert!(!got.iter().flatten().any(named), "{said}: {got:?}");
    }
    let times = Web::CloseTab(Some("New York Times".into()));
    let got = hear("close the New York Times tab", "Google Chrome", None);
    assert_eq!(got, Some(vec![on("", times)]));
}
/// What a browser is named in and is none of its work, and what only sounds
/// like it. A model reads these, or another part of the reader.
#[test]
fn nothing_of_a_browser_is_guessed() {
    for said in [
        "Search for the meaning of life",
        "Search the web for heat pumps",
        "Google the weather in Austin",
        "Go to the library tab in Steam",
        "Look up the capital of Peru",
        "Find a synonym for happy",
        "Play it on YouTube",
        "Play something on YouTube",
        "Search for it on YouTube",
        "Open Chrome and find me the cheapest flight to Rome",
        "Open the letter with a warm greeting",
        "Open my account on Amazon",
        "Go back to the introduction",
        "Go back to the last paragraph and fix it",
        "Refresh my memory about the French Revolution",
        "Close all my tabs",
        "Write a script that opens a new tab",
        "Make a new tab in Excel",
        "Don't open a new tab",
        "How do I open a new tab",
        "Open YouTube and write a poem about it",
        "Play a video",
    ] {
        let got = hear(said, "Notepad", None);
        let web = |a: &Act| matches!(a, Act::Web { .. });
        assert!(!got.iter().flatten().any(web), "{said}: {got:?}");
    }
    // These have a meaning of their own, and keep it.
    let find = Act::Find {
        app: Some("Google Chrome".into()),
        text: "invoice".into(),
    };
    held(vec![
        ("Find invoice in Chrome", vec![find]),
        (
            "Close Chrome",
            vec![Act::Close {
                app: Some("Google Chrome".into()),
            }],
        ),
        (
            "Open Chrome",
            vec![Act::Open {
                app: "Google Chrome".into(),
            }],
        ),
        (
            "Play the next song",
            vec![Act::Media {
                player: None,
                key: Key::Next,
            }],
        ),
        (
            "Take a note that I should search YouTube for lofi",
            vec![Act::Note {
                text: "I should search YouTube for lofi".into(),
            }],
        ),
    ]);
}
/// It is tried on every request, and a long one is read at every "and".
#[test]
fn it_takes_no_time() {
    let apps = pc();
    let prefs = Preferences::default();
    let cx = Context {
        apps: &apps,
        prefs: &prefs,
        front: None,
        last: None,
    };
    let long = "open youtube and search for one and two and three, four, five and close it and ";
    let start = std::time::Instant::now();
    for _ in 0..10 {
        understand(&long.repeat(3), &cx);
        understand(long, &cx);
    }
    let each = start.elapsed() / 20;
    println!("{each:?} each");
    assert!(each < std::time::Duration::from_millis(100), "{each:?}");
}
