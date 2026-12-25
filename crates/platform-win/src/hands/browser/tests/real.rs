//! What only a real browser can show: a page that asks before it is left, a
//! private window, one that is minimized or in full screen, and many tabs.
//! SABLE_BROWSER is its file. It has a profile of its own, no sound, and is on
//! the desktop of the test.
use super::*;

fn start(browser: &Browser, more: &[&str]) {
    assert!(stage::here());
    #[allow(clippy::zombie_processes)]
    std::process::Command::new(&browser.file)
        .arg(format!("--user-data-dir={}", browser.profile.display()))
        .args(["--no-first-run", "--no-default-browser-check"])
        .args(["--mute-audio", "--disable-sync"])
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
                    assert_eq!(steer(app, Steer::NewTab, &terms), Ok(Steered::Asks));
                }
                for _ in 0..2 {
                    let came = close(app, None, &terms);
                    println!("close: {came:?}");
                    assert_eq!(came, Ok(Closed::Asks(asks.take())));
                    wait(1000);
                    assert!(called(app).contains("Touched page"), "{}", called(app));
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
            start(&browser, &["--incognito", &page(&browser, "Secret", "")]);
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
                    true => &["--incognito", &page],
                    false => &[&page],
                };
                start(&browser, how);
                let app = browser.window(&format!("{name} page"));
                wait(3000);
                let exe = match browser.file.contains("vivaldi") {
                    true => "vivaldi",
                    false => "chrome",
                };
                let told = std::thread::spawn(move || unsafe {
                    CoInitializeEx(None, COINIT_MULTITHREADED).unwrap();
                    let uia: IUIAutomation =
                        CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
                    let start = Instant::now();
                    let mut last = None;
                    while start.elapsed() < Duration::from_secs(4) {
                        let from = Instant::now();
                        let root = uia.ElementFromHandle(HWND(app.window as _));
                        let now = root.and_then(|root| sealed::inside(&uia, &root, exe));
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
                assert_eq!(told.join().unwrap(), Some(Ok(Some(private))));
            }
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
            // Until it was seen once there is nothing to read.
            assert_eq!(names(app, &terms), Err(Why::Asleep));
            assert_eq!(close(app, None, &terms), Err(Why::Asleep));
            show(SW_RESTORE);
            assert_eq!(names(app, &terms).unwrap().len(), 3);
            show(SW_MINIMIZE);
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
        start(&browser, &["--start-fullscreen", &all[0], &all[1]]);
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
        start(&browser, &["--window-size=900,700"]);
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
