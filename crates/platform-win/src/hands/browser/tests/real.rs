//! What only a real browser can show: a page that asks before it is left, a
//! private window, one that is minimized or in full screen, and many tabs.
//! SABLE_BROWSER is its file. It has a profile of its own, no sound, and is on
//! the desktop of the test.
use super::*;

fn start(browser: &Browser, more: &[&str]) {
    assert!(stage::here());
    #[allow(clippy::zombie_processes)]
    std::process::Command::new(&browser.file)
        .args(stage::browser(&browser.file, &browser.profile))
        .args(more)
        .spawn()
        .unwrap();
}
/// One more of it, with a profile of its own in the other's.
fn second(browser: Browser, name: &str) -> Browser {
    let profile = browser.profile.join(name);
    std::fs::create_dir_all(&profile).unwrap();
    Browser { profile, ..browser }
}
fn page(browser: &Browser, name: &str, body: &str) -> String {
    let file = browser.profile.join(format!("{name}.html"));
    let html = format!("<!doctype html><title>{name} page</title><h1>{name}</h1>{body}");
    std::fs::write(&file, html).unwrap();
    file.to_string_lossy().into_owned()
}
fn pages(browser: &Browser, names: &[&str]) -> Vec<String> {
    names.iter().map(|n| page(browser, n, "")).collect()
}
fn wait(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms))
}
/// It asks once somebody has touched it, and says that in its name.
const ASKS: &str = "<p style='height:2000px'>text</p><script>\
    addEventListener('mousedown',()=>document.title='Touched page');\
    addEventListener('beforeunload',e=>{e.preventDefault();e.returnValue='x'})</script>";
fn touch(app: App) {
    let h = HWND(app.window as _);
    let mut size = RECT::default();
    unsafe { GetClientRect(h, &mut size).unwrap() };
    let at = LPARAM((((size.bottom * 2 / 3) as isize) << 16) | (size.right / 2) as isize);
    for (message, buttons) in [(WM_MOUSEMOVE, 0), (WM_LBUTTONDOWN, 1), (WM_LBUTTONUP, 0)] {
        unsafe { PostMessageW(Some(h), message, WPARAM(buttons), at).unwrap() }
    }
    assert!(soon(app, "Touched page"));
}

/// Twice, for the second one is where the text was lost.
#[test]
#[ignore = "a real browser: set SABLE_BROWSER"]
fn a_page_that_asks_keeps_its_tab() {
    stage::run(
        "hands::browser::tests::real::a_page_that_asks_keeps_its_tab",
        || {
            for reload in [false, true] {
                // The one before still waits for its answer.
                let browser = second(Browser::here(), &reload.to_string());
                browser.open(&page(&browser, "Plain", ""));
                let app = browser.window("Plain page");
                browser.open(&page(&browser, "Letter", ASKS));
                assert!(soon(app, "Letter page"));
                wait(1500);
                touch(app);
                let terms = Terms::free();
                // Only what makes it ask knows the name. After that nothing is
                // read, for Vivaldi does not answer then.
                let mut asks = (!reload).then(|| "Touched page".to_owned());
                if reload {
                    let came = steer(app, Steer::Reload, &terms);
                    println!("reload: {came:?}");
                    assert_eq!(came, Ok(Steered::Asks));
                    if browser.exe() != "firefox" {
                        assert_eq!(steer(app, Steer::NewTab, &terms), Ok(Steered::Asks));
                    }
                }
                for _ in 0..2 {
                    let start = Instant::now();
                    let came = close(app, None, &terms);
                    println!("close: {came:?}, {} ms", start.elapsed().as_millis());
                    assert_eq!(came, Ok(Closed::Asks(asks.take())));
                    wait(1000);
                    assert!(called(app).contains("Touched page"), "{}", called(app));
                }
                // The question of Firefox belongs to its tab, and the others
                // go on. That tab is as safe from beside it.
                if browser.exe() == "firefox" {
                    assert_eq!(steer(app, Steer::NewTab, &terms), Ok(Steered::Did));
                    let came = close(app, Some("Touched page"), &terms);
                    println!("close by its name: {came:?}");
                    assert_eq!(came, Ok(Closed::Asks(None)));
                    wait(1000);
                    let all = names(app, &terms).unwrap();
                    assert!(all.iter().any(|n| n == "Touched page"), "{all:?}");
                }
            }
        },
    );
}
#[test]
#[ignore = "a real browser: set SABLE_BROWSER"]
fn a_private_window_is_left_alone() {
    stage::run(
        "hands::browser::tests::real::a_private_window_is_left_alone",
        || {
            let browser = Browser::here();
            browser.open(&page(&browser, "Plain", ""));
            let plain = browser.window("Plain page");
            let secret = page(&browser, "Secret", "");
            start(&browser, &[browser.alone(), &secret]);
            let app = browser.window("Secret page");
            wait(1500);
            let terms = Terms::free();
            let start = Instant::now();
            let is = |app| is_private(app, true, &terms);
            assert_eq!(is(app), Ok(true));
            println!("private: {} ms", start.elapsed().as_millis());
            let start = Instant::now();
            assert_eq!(is(plain), Ok(false));
            println!("not private: {} ms", start.elapsed().as_millis());
            assert!(names(plain, &terms).is_ok());
            assert!(look(plain, None, &terms).is_ok());
            assert_eq!(names(app, &terms), Err(Why::Sealed));
            assert_eq!(look(app, None, &terms).map(|v| v.title), Err(Why::Sealed));
            assert_eq!(tab(app, &To::Next, &terms), Err(Why::Sealed));
            assert_eq!(steer(app, Steer::Reload, &terms), Err(Why::Sealed));
            assert_eq!(close(app, None, &terms), Err(Why::Sealed));
            wait(500);
            assert!(called(app).contains("Secret page"));
        },
    );
}
/// Dictation asks a window that nobody has read before, without the hands.
/// What it is told at first, and when it is told more.
#[test]
#[ignore = "a real browser: set SABLE_BROWSER"]
fn a_window_that_nobody_has_read_says_whether_it_is_private() {
    use windows::Win32::System::Com::*;
    stage::run(
        "hands::browser::tests::real::a_window_that_nobody_has_read_says_whether_it_is_private",
        || {
            for private in [false, true] {
                let browser = second(Browser::here(), &private.to_string());
                // The first one is still there when the second is looked for.
                let name = if private { "Secret" } else { "Plain" };
                let page = page(&browser, name, "");
                let how: &[&str] = match private {
                    true => &[browser.alone(), &page],
                    false => &[&page],
                };
                start(&browser, how);
                let app = browser.window(&format!("{name} page"));
                wait(3000);
                let exe = browser.exe();
                // Firefox and Edge say it there, and nothing further inside.
                let title = called(app);
                println!("{title}");
                let titled = sealed::is_private(&title);
                let told = std::thread::spawn(move || unsafe {
                    CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
                    let uia: IUIAutomation =
                        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
                    let start = Instant::now();
                    let mut last = None;
                    while start.elapsed() < Duration::from_secs(4) {
                        let from = Instant::now();
                        let root = uia.ElementFromHandle(HWND(app.window as _));
                        // And what tells the page with the passwords.
                        let now = root.and_then(|root| {
                            let open = list::sealed_inside(&uia, &root)?.map(|sealed| !sealed);
                            Ok((sealed::inside(&uia, &root, &exe)?, open))
                        });
                        let now = now.map_err(|e| e.code().0);
                        if last.as_ref() != Some(&now) {
                            let (at, took) = (start.elapsed(), from.elapsed());
                            println!("private {private}: {now:?} at {at:?}, asked for {took:?}");
                            last = Some(now)
                        }
                        wait(20)
                    }
                    last
                });
                let told = told.join().unwrap();
                let Some(Ok((Some(inside), Some(true)))) = told else {
                    panic!("{told:?}")
                };
                assert_eq!(titled || inside, private);
            }
        },
    );
}
const SOON: Duration = Duration::from_secs(5);
/// F11, posted to this window alone, into full screen and out of it.
fn full_screen(h: isize) {
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_F11;
    for (message, how) in [(WM_KEYDOWN, 0x0057_0001), (WM_KEYUP, 0xC057_0001u32)] {
        let (key, how) = (WPARAM(VK_F11.0 as usize), LPARAM(how as isize));
        unsafe { PostMessageW(Some(HWND(h as _)), message, key, how).unwrap() }
    }
}
/// There the bar with the sign is out of sight, and still there without it.
#[test]
#[ignore = "a real Vivaldi: set SABLE_BROWSER"]
fn vivaldi_in_full_screen_is_not_taken_for_a_plain_window() {
    use windows::Win32::System::Com::*;
    stage::run(
        "hands::browser::tests::real::vivaldi_in_full_screen_is_not_taken_for_a_plain_window",
        || {
            let browser = Browser::here();
            assert_eq!(browser.exe(), "vivaldi");
            let secret = page(&browser, "Secret", "");
            start(&browser, &[browser.alone(), &secret]);
            let app = browser.window("Secret page");
            let h = app.window;
            let asked = std::thread::spawn(move || unsafe {
                CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
                let uia: IUIAutomation =
                    CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
                // Until it says this, for five seconds at most.
                let told = |what: Option<bool>| {
                    let end = Instant::now() + SOON;
                    loop {
                        let root = uia.ElementFromHandle(HWND(h as _)).unwrap();
                        let now = sealed::inside(&uia, &root, "vivaldi").unwrap();
                        if now == what || Instant::now() > end {
                            return now;
                        }
                        println!("{now:?}, {:?} before the end", end - Instant::now());
                        wait(20)
                    }
                };
                let mut all = vec![told(Some(true))];
                for then in [None, Some(true)] {
                    full_screen(h);
                    all.push(told(then))
                }
                all
            });
            let asked = asked.join().unwrap();
            assert_eq!(asked, [Some(true), None, Some(true)]);
            // Ask leaves it alone as well, there and here.
            let terms = Terms::free();
            assert_eq!(names(app, &terms), Err(Why::Sealed));
            full_screen(h);
            let start = Instant::now();
            while names(app, &terms) == Err(Why::Sealed) && start.elapsed() < SOON {
                wait(50)
            }
            assert_eq!(names(app, &terms), Err(Why::Unclear));
            let read = look(app, None, &terms).map(|v| v.title);
            assert_eq!(read, Err(Why::Unclear));
            // Minimized it gives no place for the bar either.
            let _ = unsafe { ShowWindow(HWND(h as _), SW_MINIMIZE) };
            wait(800);
            for _ in 0..2 {
                assert_eq!(names(app, &terms), Err(Why::Asleep));
                assert_eq!(close(app, None, &terms), Err(Why::Asleep));
                let read = look(app, None, &terms).map(|v| v.title);
                assert_eq!(read, Err(Why::Asleep));
            }
        },
    );
}
/// What was called "Close" in a page is gone with the page, and the cross of
/// the window has the same name.
#[test]
#[ignore = "a real browser: set SABLE_BROWSER"]
fn the_cross_of_the_window_is_not_found_for_that_of_a_page() {
    stage::run(
        "hands::browser::tests::real::the_cross_of_the_window_is_not_found_for_that_of_a_page",
        || {
            let browser = Browser::here();
            browser.open(&page(&browser, "Plain", ""));
            let app = browser.window("Plain page");
            let body = "<button>Refresh</button><button id=b onclick=\"b.remove();\
                document.title='Quiet page'\">Close</button>";
            browser.open(&page(&browser, "Banner", body));
            assert!(soon(app, "Banner page"));
            wait(1500);
            let terms = Terms::free();
            let press = |view: &View, name: &str| {
                let is = |i: &&Item| i.kind == Kind::Button && i.name == name;
                let on = view.items.iter().find(is).unwrap().n;
                work(view.id, on, Work::Press, None, &terms)
            };
            // One that does nothing is not said to have done something.
            let view = look(app, None, &terms).unwrap();
            let came = press(&view, "Refresh");
            let nothing = match &came {
                Ok(Worked::Unseen { .. }) => true,
                // Chrome and Edge count the memory in the name of a tab.
                Ok(Worked::Seen {
                    change: Change::Page { new, .. },
                    ..
                }) => new.iter().all(|n| n.starts_with("Banner page")),
                _ => false,
            };
            assert!(nothing, "{came:?}");
            let close = || find(app, "Close", &[Kind::Button], &terms);
            let Ok(Found::One(view)) = close() else {
                panic!("that of the page is not found")
            };
            println!("{:?}", press(&view, "Close"));
            assert!(soon(app, "Quiet page"));
            for _ in 0..2 {
                assert_eq!(close(), Ok(Found::Missing));
            }
            let any = find(app, "close", &[], &terms);
            assert_eq!(any, Ok(Found::Missing));
            assert_eq!(names(app, &terms).unwrap(), ["Plain page", "Quiet page"]);
        },
    );
}
#[test]
#[ignore = "a real browser: set SABLE_BROWSER"]
fn a_window_that_is_out_of_sight() {
    stage::run(
        "hands::browser::tests::real::a_window_that_is_out_of_sight",
        || {
            let browser = Browser::here();
            let all = pages(&browser, &["Alpha", "Beta", "Gamma"]);
            start(
                &browser,
                &all.iter().map(String::as_str).collect::<Vec<_>>(),
            );
            let app = browser.window("Alpha page");
            wait(2500);
            let h = HWND(app.window as _);
            let show = |how| {
                let _ = unsafe { ShowWindow(h, how) };
                wait(800)
            };
            let terms = Terms::free();
            show(SW_MINIMIZE);
            // Until it was seen once there is nothing to read. Firefox tells of
            // its tabs also then, once it has them.
            if browser.exe() == "firefox" {
                match names(app, &terms) {
                    Ok(all) => assert_eq!(all.len(), 3),
                    Err(why) => assert_eq!(why, Why::Asleep),
                }
            } else {
                assert_eq!(names(app, &terms), Err(Why::Asleep));
                assert_eq!(close(app, None, &terms), Err(Why::Asleep));
            }
            show(SW_RESTORE);
            // Edge takes a moment to tell of them, and on a busy PC a page may
            // still be called by its address.
            let start = Instant::now();
            let named = |all: &[String]| {
                let page = |n: &str| all.iter().any(|a| a == n);
                ["Alpha page", "Beta page", "Gamma page"].map(page) == [true; 3]
            };
            while !named(&names(app, &terms).unwrap()) {
                assert!(start.elapsed() < Duration::from_secs(20));
                wait(100)
            }
            println!("they are there after {} ms", start.elapsed().as_millis());
            show(SW_MINIMIZE);
            // Edge has forgotten them then, and says so to everything.
            if browser.exe() == "msedge" {
                assert_eq!(names(app, &terms), Err(Why::Asleep));
                let beta = To::Named("Beta page".into());
                assert_eq!(tab(app, &beta, &terms), Err(Why::Asleep));
                assert_eq!(close(app, Some("Beta page"), &terms), Err(Why::Asleep));
                show(SW_RESTORE);
                assert_eq!(names(app, &terms).unwrap().len(), 3);
                return;
            }
            assert_eq!(names(app, &terms).unwrap().len(), 3);
            println!("{:?}", tab(app, &To::Named("Gamma page".into()), &terms));
            let came = close(app, Some("Beta page"), &terms);
            println!("{came:?}");
            assert!(
                matches!(came, Err(Why::Asleep) | Ok(Closed::Gone(_))),
                "{came:?}"
            );
            show(SW_RESTORE);
            println!("{:?}", names(app, &terms));
        },
    );
}
/// In full screen, and with more tabs than there is room for.
#[test]
#[ignore = "a real browser: set SABLE_BROWSER"]
fn tabs_that_nobody_sees() {
    stage::run("hands::browser::tests::real::tabs_that_nobody_sees", || {
        let browser = Browser::here();
        let all = pages(&browser, &["Alpha", "Beta"]);
        let firefox = browser.exe() == "firefox";
        match firefox {
            true => start(&browser, &["-kiosk", &all[0], &all[1]]),
            false => start(&browser, &["--start-fullscreen", &all[0], &all[1]]),
        }
        let app = browser.window("Alpha page");
        wait(2500);
        let terms = Terms::free();
        println!("{:?}", names(app, &terms));
        println!("{:?}", tab(app, &To::Next, &terms));
        println!("{:?}", close(app, None, &terms));

        let browser = second(browser, "second");
        let all: Vec<String> = (10..70)
            .map(|n| page(&browser, &format!("Number{n}"), ""))
            .collect();
        match firefox {
            true => start(&browser, &["-width", "900", "-height", "700"]),
            false => start(&browser, &["--window-size=900,700"]),
        }
        wait(4000);
        start(
            &browser,
            &all.iter().map(String::as_str).collect::<Vec<_>>(),
        );
        let app = browser.window("Number");
        wait(10000);
        // Chrome tells of those there is room for, and of no other.
        let there = names(app, &terms).unwrap();
        println!("{} tabs", there.len());
        for n in [12, 40, 68] {
            let to = To::Named(format!("Number{n} page"));
            let start = Instant::now();
            let came = tab(app, &to, &terms);
            println!("{n}: {came:?}, {} ms", start.elapsed().as_millis());
        }
        assert!(there.len() > 30);
    });
}
