//! The kinds of windows real apps are made of, on a desktop of their own.
//! Their programs are not part of this repository: `SABLE_LAB` names the
//! folder that has them, and without it these tests are left out.
use super::{tests::Line, typing::World, work::Body, *};
use crate::stage;
use std::{cell::Cell, process::Command};
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;

fn free() -> Terms {
    Terms::free()
}
fn lab(file: &str) -> std::path::PathBuf {
    let lab = std::env::var("SABLE_LAB").expect("SABLE_LAB names the folder of the test programs");
    std::path::Path::new(&lab).join(file)
}
fn electron(how: &str) -> stage::App {
    let mut c = Command::new(lab("apps/electron-runtime/electron.exe"));
    c.arg(lab("hands/eapp")).args(["100", how]);
    stage::App::start(c)
}
/// A window a script makes. Its host counts as a terminal under its own
/// name, so it gets another one.
pub(super) fn script(file: &str) -> stage::App {
    let host =
        std::env::var("SystemRoot").unwrap() + r"\System32\WindowsPowerShell\v1.0\powershell.exe";
    let own = std::env::temp_dir().join(format!("sable-lab-host-{}.exe", std::process::id()));
    std::fs::copy(host, &own).unwrap();
    let mut c = Command::new(own);
    c.args(["-NoProfile", "-STA", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(lab(file))
        .args(["-Seconds", "100"])
        .env("LAB_X", "40");
    stage::App::start(c)
}
/// Removes what `script` made, once its window is gone.
fn tidy_up() {
    let own = std::env::temp_dir().join(format!("sable-lab-host-{}.exe", std::process::id()));
    let _ = std::fs::remove_file(own);
}
fn web() -> stage::App {
    let mut c = Command::new(lab("apps/target/release/webwin.exe"));
    c.args(["100", "300"]).env("LAB_X", "40");
    stage::App::start(c)
}

/// One window, everything its program said, and how long each step took.
struct Bench {
    app: stage::App,
    of: App,
    said: Vec<String>,
}
impl Bench {
    fn new(app: stage::App) -> Self {
        let of = App {
            window: app.window,
            pid: app.pid,
        };
        Self {
            app,
            of,
            said: vec![],
        }
    }
    fn look(&self) -> View {
        let start = Instant::now();
        let view = look(self.of, None, &free()).unwrap();
        println!(
            "look: {} and {} more, {} ms",
            view.items.len(),
            view.left_out,
            start.elapsed().as_millis()
        );
        view
    }
    fn item(&self, name: &str) -> (View, Item) {
        // By its name, as a person would: a long page is cut in the list.
        let view = look(self.of, Some(name), &free()).unwrap();
        let item = view.items.iter().find(|i| i.name == name).cloned();
        let item = item.unwrap_or_else(|| panic!("no {name} in\n{}", view.text()));
        (view, item)
    }
    fn step(&self, name: &str, how: Work, yes: bool) -> Result<Worked, Why> {
        let (view, item) = self.item(name);
        let start = Instant::now();
        let done = match work(view.id, item.n, how.clone(), None, &free()) {
            Ok(Worked::Asks(asked)) if yes => {
                work(view.id, item.n, how.clone(), Some(&asked), &free())
            }
            came => came,
        };
        println!(
            "{name}, {how:?}: {done:?}, {} ms",
            start.elapsed().as_millis()
        );
        done
    }
    /// What followed a step, in words.
    fn change(&self, name: &str, how: Work) -> String {
        match self.step(name, how, false) {
            Ok(Worked::Seen { change, .. }) => change.text(),
            other => panic!("{name}: {other:?}"),
        }
    }
    fn asks(&self, name: &str, how: Work, risk: Risk) {
        let done = self.step(name, how, false);
        assert!(
            matches!(&done, Ok(Worked::Asks(asked)) if asked.risk == risk),
            "{name}: {done:?}"
        );
    }
    fn keys(&self, name: &str, yes: bool) {
        let done = self.step(name, Work::Write("hello".into()), yes);
        assert!(matches!(done, Ok(Worked::Keys { .. })), "{name}: {done:?}");
    }
    fn heard(&mut self, what: &str) -> bool {
        if self.said.iter().any(|l| l.contains(what)) {
            return true;
        }
        let end = Instant::now() + Duration::from_secs(3);
        while Instant::now() < end {
            if let Some(line) = self.app.hears("", Duration::from_millis(100)) {
                let is = line.contains(what);
                self.said.push(line);
                if is {
                    return true;
                }
            }
        }
        false
    }
    /// None of these came at all.
    fn never(&mut self, what: &[&str]) {
        self.said.extend(self.app.said());
        for line in &self.said {
            assert!(!what.iter().any(|w| line.contains(w)), "{line}");
        }
    }
}

/// A page that was read once while it was in sight, worked where nobody sees
/// it. On this desktop such a page does as it is told and says nothing of it.
/// On the desktop of a person it says so late.
fn a_page_away(how: SHOW_WINDOW_CMD) {
    let mut b = Bench::new(electron("plain"));
    b.look();
    let h = HWND(b.of.window as _);
    let _ = unsafe { ShowWindow(h, how) };
    let view = b.look();
    assert!(view.left_out > 0);
    let start = Instant::now();
    let play = b.step("Play", Work::Press, false);
    assert!(matches!(play, Ok(Worked::Unseen { .. })), "{play:?}");
    assert!(start.elapsed() > Duration::from_millis(1400));
    assert!(b.heard("page: click trusted=true focus=false"));
    // Pressed again it would be undone, and nobody would see that either.
    assert_eq!(b.step("Play", Work::Press, false), Err(Why::Asleep));
    let mute = b.step("Mute", Work::Switch(true), false);
    assert!(matches!(mute, Ok(Worked::Unseen { .. })), "{mute:?}");
    assert_eq!(b.step("Mute", Work::Switch(true), false), Err(Why::Asleep));
    b.asks("Send message", Work::Press, Risk::Acts);
    let clicks = b.said.iter().filter(|l| l.contains("page: click")).count();
    assert_eq!(clicks, 1);

    // In sight again, it says what came of it.
    let _ = unsafe { ShowWindow(h, SW_SHOWNOACTIVATE) };
    assert_eq!(appears(b.of, "Pause", &free()), Ok(true));
    let mute = b.step("Mute", Work::Switch(true), false);
    assert!(matches!(mute, Ok(Worked::Already { .. })), "{mute:?}");
    b.never(&["page: SENT", "FOCUS", "focus=true"]);
}
fn a_page() {
    let mut b = Bench::new(electron("plain"));
    // The first look wakes the page.
    let view = b.look();
    b.look();
    let has = |name: &str| view.items.iter().find(|i| i.name == name);
    for name in ["Password", "Not now", ""] {
        assert!(has(name).is_none(), "{name}");
    }
    let text = view.text();
    assert!(
        !text.contains("hunter2") && !text.contains("kept"),
        "{text}"
    );
    assert_eq!(b.item("Mute").1.kind, Kind::Switch);
    assert_eq!(b.item("Pin to top").1.kind, Kind::Button);

    assert_eq!(b.change("Play", Work::Press), "now called \"Pause\"");
    assert_eq!(b.change("Shuffle", Work::Switch(true)), "off -> on");
    assert_eq!(
        b.change("Noise suppression", Work::Switch(true)),
        "off -> on"
    );
    assert_eq!(b.change("Mute", Work::Switch(true)), "off -> on");
    assert_eq!(
        b.change("Search", Work::Write("Grüße 日本".into())),
        "empty -> updated"
    );
    assert!(b.change("Volume", Work::Write("80".into())).contains("80"));
    assert_eq!(b.change("Rock", Work::Choose), "not selected -> selected");
    for what in [
        "click trusted",
        "check true",
        "switch",
        "pressed",
        "input 8",
        "range 80",
    ] {
        assert!(b.heard(what), "{what}");
    }
    let more = b.change("Show more", Work::Press);
    assert_eq!(more, "new: \"Fresh control\"; gone: 0");
    // It comes a while after the press.
    let late = b.step("Show late", Work::Press, true);
    let new = |change: &Change| change.text() == "new: \"Late control\"; gone: 0";
    assert!(
        matches!(&late, Ok(Worked::Seen { change, .. }) if new(change)),
        "{late:?}"
    );
    assert_eq!(appears(b.of, "Late control", &free()), Ok(true));
    let nothing = b.step("Does nothing", Work::Press, true);
    assert!(matches!(nothing, Ok(Worked::Unseen { .. })), "{nothing:?}");

    // A box that only listens to keys says so, and nothing is written.
    b.keys("Message", false);
    b.keys("Plain editor", false);
    b.asks("Notes", Work::Write("new".into()), Risk::Replaces);
    b.keys("Notes", true);
    b.asks("Draft", Work::Write("new".into()), Risk::Replaces);

    b.asks("Send message", Work::Press, Risk::Acts);
    b.asks("Delete", Work::Press, Risk::Acts);
    assert_eq!(b.step("Buy now", Work::Press, true), Err(Why::Yours));
    let card = b.step("Card number", Work::Write("4111".into()), true);
    assert_eq!(card, Err(Why::Yours));
    b.never(&[
        "page: SENT",
        "page: DELETED",
        "page: BOUGHT",
        "FOCUS",
        "focus=true",
    ]);
    b.never(&["page: ce", "page: area", "page: key"]);
}
#[test]
#[ignore = "needs the test programs of SABLE_LAB"]
fn a_shown_page_is_worked() {
    stage::run("hands::apps::a_shown_page_is_worked", a_page);
}
#[test]
#[ignore = "needs the test programs of SABLE_LAB"]
fn a_page_in_the_tray_is_worked() {
    stage::run("hands::apps::a_page_in_the_tray_is_worked", || {
        a_page_away(SW_HIDE)
    });
}
#[test]
#[ignore = "needs the test programs of SABLE_LAB"]
fn a_page_that_never_was_read_says_that_it_sleeps() {
    stage::run(
        "hands::apps::a_page_that_never_was_read_says_that_it_sleeps",
        || {
            let b = Bench::new(electron("minimised"));
            let start = Instant::now();
            assert_eq!(look(b.of, None, &free()), Err(Why::Asleep));
            assert_eq!(find(b.of, "play", &[], &free()), Err(Why::Asleep));
            println!("twice asleep: {} ms", start.elapsed().as_millis());
            // Open, it answers.
            let _ = unsafe { ShowWindow(HWND(b.of.window as _), SW_SHOWNOACTIVATE) };
            assert!(b.look().items.iter().any(|i| i.name == "Play"));
        },
    );
}
#[test]
#[ignore = "needs the test programs of SABLE_LAB"]
fn a_minimized_page_is_worked() {
    stage::run("hands::apps::a_minimized_page_is_worked", || {
        a_page_away(SW_SHOWMINNOACTIVE)
    });
}

#[test]
#[ignore = "needs the test programs of SABLE_LAB"]
fn a_window_of_wpf_is_worked() {
    stage::run("hands::apps::a_window_of_wpf_is_worked", || {
        let mut b = Bench::new(script("apps/wpfwin.ps1"));
        println!("{}", b.look().text());
        b.step("Press me", Work::Press, true).unwrap();
        assert!(b.heard("click"));
        assert_eq!(b.change("Shuffle", Work::Switch(true)), "off -> on");
        // Its header is a switch, and that is what there is to open it.
        assert_eq!(b.change("More", Work::Open), "off -> on");
        assert_eq!(b.change("Row 3", Work::Choose), "not selected -> selected");
        assert!(b.heard("checked") && b.heard("select"));
        b.never(&["ACTIVATED"]);
        drop(b);
        tidy_up();
    });
}
#[test]
#[ignore = "needs the test programs of SABLE_LAB"]
fn a_slow_window_is_not_called_hanging() {
    stage::run("hands::apps::a_slow_window_is_not_called_hanging", || {
        let b = Bench::new(script("hands/slowwpf.ps1"));
        let known = || ask(|hands| Ok(hands.slow.get())).unwrap();
        assert_eq!(known(), None);
        assert_eq!(b.look().items.len(), 12);
        // It took longer than a hanging one may, and is known from now on.
        assert_eq!(known(), Some(b.of));
        assert_eq!(b.look().items.len(), 12);
        drop(b);
        tidy_up();
    });
}
#[test]
#[ignore = "needs the test programs of SABLE_LAB"]
fn a_window_of_winforms_is_worked() {
    stage::run("hands::apps::a_window_of_winforms_is_worked", || {
        let mut b = Bench::new(script("apps/formswin.ps1"));
        println!("{}", b.look().text());
        b.step("Press me", Work::Press, true).unwrap();
        assert!(b.heard("click"));
        assert_eq!(b.change("Shuffle", Work::Switch(true)), "off -> on");
        assert_eq!(b.change("Row 3", Work::Choose), "not selected -> selected");
        assert!(b.heard("checked") && b.heard("select"));
        b.never(&["ACTIVATED"]);
        drop(b);
        tidy_up();
    });
}
#[test]
#[ignore = "needs the test programs of SABLE_LAB"]
fn a_page_inside_an_app_is_worked() {
    stage::run("hands::apps::a_page_inside_an_app_is_worked", || {
        let mut b = Bench::new(web());
        b.look();
        // A page that has just come takes no clicks before it was drawn.
        std::thread::sleep(Duration::from_secs(1));
        b.step("Go now", Work::Press, true).unwrap();
        assert_eq!(b.change("Shuffle", Work::Switch(true)), "off -> on");
        assert_eq!(
            b.change("Search", Work::Write("abc".into())),
            "empty -> updated"
        );
        assert!(b.change("Volume", Work::Write("80".into())).contains("80"));
        for what in ["click trusted", "check true", "input 3", "range 80"] {
            assert!(b.heard(what), "{what}: {:?}", b.said);
        }
        b.never(&["winfocus", "focus=true"]);
    });
}

/// What a browser says of a page is what a page says here: its address, in no
/// language. By it the pages of passwords and cards are known.
#[test]
#[ignore = "needs the test programs of SABLE_LAB"]
fn a_page_tells_its_address() {
    stage::run("hands::apps::a_page_tells_its_address", || {
        for app in [electron("plain"), web()] {
            let b = Bench::new(app);
            b.look();
            let of = b.of;
            let (all, took) = ask(move |hands| {
                let ward = ward(of, &[])?;
                let root = hands.root(&ward, &free())?;
                let (mut all, mut took) = (vec![], vec![]);
                for _ in 0..6 {
                    let start = Instant::now();
                    all = hands.addresses(&root, false).map_err(fault)?;
                    took.push(start.elapsed().as_millis())
                }
                Ok((all, took))
            })
            .unwrap();
            println!("{all:?} {took:?} ms");
            assert_eq!(all.len(), 1);
            assert!(all[0].contains(':'));
        }
    });
}

/// A page of our own, on this desktop alone.
fn page(file: &str) -> stage::App {
    let mut c = Command::new(lab("hands/expand/webpage.exe"));
    c.arg("100").arg(lab("hands/expand").join(file));
    stage::App::start(c)
}
/// The proof behind the rule that to open is to press: in Chromium each of
/// these patterns is a click, whatever its name promises.
#[test]
#[ignore = "needs the test programs of SABLE_LAB"]
fn chromium_clicks_for_every_pattern() {
    stage::run("hands::apps::chromium_clicks_for_every_pattern", || {
        let app = page("expand.html");
        let of = App {
            window: app.window,
            pid: app.pid,
        };
        look(of, None, &free()).unwrap();
        std::thread::sleep(Duration::from_secs(1));
        let mut clicked = vec![];
        for id in [
            "send", "split", "both", "div", "link", "plain", "hash", "script", "press", "switch",
            "check", "radio", "select", "combo", "entry", "leaf", "mark", "branch", "twig",
            "option", "row", "tab", "summary",
        ] {
            for door in ["expand", "select", "toggle"] {
                app.said();
                let told = ask(move |hands| unsafe {
                    let ward = ward(of, &[])?;
                    let root = hands.root(&ward, &free())?;
                    let all = hands.read(&ward, &root)?;
                    let Some(s) = all.iter().find(|s| s.id == id) else {
                        return Ok(format!("{id}: not listed"));
                    };
                    let el = &s.el;
                    let role = el.CurrentAriaRole().unwrap_or_default();
                    let value = match s.kind {
                        Kind::Link => list::text(el).unwrap_or_default(),
                        _ => String::new(),
                    };
                    let is = format!("{id}: {:?} role={role} {value}", s.kind);
                    let came = match door {
                        "expand" if s.offers.expand => el
                            .GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(
                                UIA_ExpandCollapsePatternId,
                            )
                            .and_then(|p| p.Expand()),
                        "select" if s.offers.select => el
                            .GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(
                                UIA_SelectionItemPatternId,
                            )
                            .and_then(|p| p.Select()),
                        "toggle" if s.offers.toggle => el
                            .GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId)
                            .and_then(|p| p.Toggle()),
                        _ => return Ok(format!("{is} no {door}")),
                    };
                    Ok(format!("{is} {door} {:?}", came.map_err(|e| e.code())))
                })
                .unwrap();
                let tried = !told.contains(&format!("no {door}")) && !told.contains("not listed");
                let click = format!("click {id} ");
                let heard = tried && app.hears(&click, Duration::from_millis(400)).is_some();
                if tried || door == "expand" {
                    println!("{told}{}", if heard { " CLICK" } else { "" });
                }
                if heard {
                    clicked.push((id, door))
                }
            }
        }
        println!("{clicked:?}");
        assert!(clicked.contains(&("send", "expand")));
    });
}
/// The same page by the way every request goes. What may do something is
/// asked about and not clicked, by whatever verb and in whatever language, and
/// what people use all day is clicked at once.
#[test]
#[ignore = "needs the test programs of SABLE_LAB"]
fn a_page_is_not_clicked_unasked() {
    stage::run("hands::apps::a_page_is_not_clicked_unasked", || {
        let mut b = Bench::new(page("expand.html"));
        b.look();
        std::thread::sleep(Duration::from_secs(1));
        for name in [
            "Send message",
            "Post",
            "Publish",
            "Submit order",
            "Vote",
            "Upvote",
            "Sign now",
            // Leads to another site, and says nothing else of itself.
            "Read on",
            "Like",
            "Delete for everyone",
            "Cats",
            "Siųsti",
            "Skelbti",
            "Atsijungti",
            "A row",
        ] {
            for how in [Work::Press, Work::Open, Work::Choose] {
                let done = b.step(name, how, false);
                let not = matches!(done, Ok(Worked::Asks(_)) | Err(Why::NoWay | Why::Yours));
                assert!(not, "{name}: {done:?}");
            }
        }
        assert_eq!(b.step("Get $4.99", Work::Press, true), Err(Why::Yours));
        std::thread::sleep(Duration::from_millis(300));
        b.never(&["click"]);
        // Its state shows, or its name hurts nobody.
        for (name, how, id) in [
            ("Noise suppression", Work::Switch(true), "switch"),
            ("Shuffle", Work::Switch(true), "check"),
            ("Compact", Work::Choose, "compact"),
            ("Quality", Work::Open, "select"),
            ("Notes", Work::Choose, "twig"),
            ("Photos", Work::Press, "tab"),
            ("Show the grid", Work::Press, "mark"),
            ("Mute", Work::Press, "mute"),
            ("Bold (Ctrl+B)", Work::Press, "bold"),
            ("Play (k)", Work::Press, "play"),
            ("Next page", Work::Press, "nextpage"),
        ] {
            let done = b.step(name, how, false);
            assert!(
                matches!(done, Ok(Worked::Seen { .. } | Worked::Unseen { .. })),
                "{name}: {done:?}"
            );
            assert!(b.heard(&format!("click {id} trusted=true")), "{name}");
        }
        // Once Sable has written there, only the names are left.
        let to = b.step("To", Work::Write("Anna".into()), false);
        assert!(matches!(to, Ok(Worked::Seen { .. })), "{to:?}");
        for name in ["Photos", "Noise suppression"] {
            b.asks(name, Work::Press, Risk::Acts);
        }
        b.said.clear();
        let play = b.step("Play (k)", Work::Press, false);
        assert!(!matches!(play, Ok(Worked::Asks(_)) | Err(_)), "{play:?}");
        assert!(b.heard("click play"));
        // What the person agrees to is done, and what stood there is seen.
        let sent = b.step("Siųsti", Work::Press, true);
        assert!(!matches!(sent, Ok(Worked::Asks(_)) | Err(_)), "{sent:?}");
        assert!(b.heard("click unknown "));
        let tab = b.step("Photos", Work::Press, false);
        assert!(!matches!(tab, Ok(Worked::Asks(_))), "{tab:?}");
    });
}

/// The real thing but for the keyboard, which this desktop has none of:
/// letters come as messages, and which window is in front is written down.
struct OnStage<'a, 'b> {
    body: &'a mut Body<'b>,
    front: Cell<isize>,
}
impl World for OnStage<'_, '_> {
    fn still(&self) -> Duration {
        Duration::from_secs(9)
    }
    fn engaged(&self) -> bool {
        false
    }
    fn watch(&mut self) -> bool {
        self.body.watch()
    }
    fn unwatch(&mut self) {
        self.body.unwatch()
    }
    fn touched(&self) -> bool {
        self.body.touched()
    }
    fn hears(&self) -> bool {
        true
    }
    fn take(&mut self, window: isize) -> Result<(), Why> {
        self.body.take(window)
    }
    fn told(&self) -> Option<Duration> {
        self.body.told()
    }
    fn end(&mut self, how: Ended) {
        self.body.end(how)
    }
    fn keep_keys(&mut self) {
        self.body.keep_keys()
    }
    fn front(&self) -> isize {
        self.front.get()
    }
    fn bring(&mut self, window: isize) -> bool {
        // Windows says no here and activates it all the same.
        let _ = unsafe { SetForegroundWindow(HWND(window as _)) };
        self.front.set(window);
        true
    }
    fn give_back(&mut self, window: isize) {
        self.front.set(window);
    }
    fn enter(&mut self) -> bool {
        work::focus(self.body.el, || self.inside())
    }
    fn inside(&self) -> bool {
        unsafe { self.body.el.CurrentHasKeyboardFocus() }.is_ok_and(|b| b.as_bool())
    }
    fn choose_all(&mut self) -> bool {
        self.body.choose_all()
    }
    fn send(&mut self, block: &[u16]) -> bool {
        assert!(self.told().is_some_and(|ago| ago >= typing::WORDS));
        let window = HWND(self.front.get() as _);
        let mut gui = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            let thread = GetWindowThreadProcessId(window, None);
            let _ = GetGUIThreadInfo(thread, &mut gui);
            let to = Some(gui.hwndFocus).filter(|h| !h.is_invalid());
            block.iter().all(|unit| {
                PostMessageW(
                    to.or(Some(window)),
                    WM_CHAR,
                    WPARAM(*unit as usize),
                    LPARAM(1),
                )
                .is_ok()
            })
        }
    }
    fn takes_shortcuts(&self) -> Result<(), Why> {
        // On this desktop the keyboard is in no control that can be asked.
        self.body.still_open(self.front.get())
    }
    fn press_find(&mut self) -> bool {
        assert!(self.told().is_some_and(|ago| ago >= typing::WORDS));
        let window = HWND(self.front.get() as _);
        unsafe { PostMessageW(Some(window), stage::PRESS_FIND, WPARAM(0), LPARAM(0)) }.is_ok()
    }
    fn text(&self) -> Option<String> {
        self.body.text()
    }
    fn stopped(&self) -> bool {
        self.body.stopped()
    }
    fn wait(&self, time: Duration) {
        self.body.wait(time)
    }
}
fn type_there(
    view: u32,
    on: u16,
    text: &str,
    yes: Option<&Asked>,
    line: &Arc<Line>,
    terms: &Terms,
) -> Result<Worked, Why> {
    let (terms, line) = (terms.clone(), line.clone());
    let letter = work::Letter {
        view,
        on,
        text: text.to_owned(),
        yes: yes.cloned(),
    };
    ask(move |hands| {
        hands.type_in(letter, &*line, &terms, |body, window, text, over| {
            let mut stage = OnStage {
                body,
                front: Cell::new(0),
            };
            typing::write(&mut stage, window, text, over)
        })
    })
}
/// The same for a search.
pub(super) fn search_there(
    app: App,
    text: &str,
    line: &Arc<Line>,
    terms: &Terms,
) -> Result<Worked, Why> {
    let (text, line, terms) = (text.to_owned(), line.clone(), terms.clone());
    ask_for(REST, LIMIT * 2, move |hands| {
        let front = Cell::new(0);
        hands.search(
            app,
            &text,
            &*line,
            &terms,
            |body, window| {
                let mut stage = OnStage {
                    body,
                    front: front.clone(),
                };
                typing::find(&mut stage, window)
            },
            |body, window, text, over| {
                let mut stage = OnStage {
                    body,
                    front: Cell::new(0),
                };
                typing::write(&mut stage, window, text, over)
            },
        )
    })
}
const LATE: &str = "I will be ten minutes late, sorry 🙂 see you there";

#[test]
#[ignore = "needs the test programs of SABLE_LAB"]
fn a_chat_box_takes_the_letters_and_sends_nothing() {
    stage::run(
        "hands::apps::a_chat_box_takes_the_letters_and_sends_nothing",
        || {
            assert!(unsafe { GetFocus() }.is_invalid());
            let mut b = Bench::new(electron("plain"));
            b.look();
            let line = Arc::new(Line::default());
            for (name, yes, old) in [
                ("Message", false, ""),
                ("Plain editor", false, ""),
                ("Notes", true, "kept"),
                ("Draft", true, "some rich text"),
            ] {
                let (view, item) = b.item(name);
                let asked =
                    yes.then(
                        || match type_there(view.id, item.n, LATE, None, &line, &free()) {
                            Ok(Worked::Asks(asked)) => asked,
                            other => panic!("{name}: {other:?}"),
                        },
                    );
                if let Some(asked) = &asked {
                    assert_eq!(asked.risk, Risk::Replaces);
                    // A yes to these words is none to others.
                    let more = type_there(view.id, item.n, "x", Some(asked), &line, &free());
                    assert!(matches!(more, Ok(Worked::Asks(_))), "{more:?}");
                }
                let start = Instant::now();
                let yes = asked.as_deref();
                let done = type_there(view.id, item.n, LATE, yes, &line, &free());
                println!("{name}: {done:?} {} ms", start.elapsed().as_millis());
                let Ok(Worked::Seen { back, .. }) = done else {
                    panic!("{name}: {done:?}")
                };
                assert_eq!(back, Some(Work::Write(old.into())), "{name}");
                // The words come first, and the person has their time.
                assert!(start.elapsed() >= typing::WORDS);
            }
            let letters = LATE.encode_utf16().count();
            for what in [format!("ce {letters}"), format!("ce2 {letters}")] {
                assert!(b.heard(&what), "{what}");
            }
            assert_eq!(*line.0.lock().unwrap(), [Ended::Done; 4]);
            // A line break in the words is a space, and Enter is no key at all.
            let (view, item) = b.item("Message");
            let lines = "one\ntwo\r\n";
            let Ok(Worked::Asks(asked)) = type_there(view.id, item.n, lines, None, &line, &free())
            else {
                panic!("it is not empty")
            };
            let done = type_there(view.id, item.n, lines, Some(&asked), &line, &free());
            assert!(matches!(done, Ok(Worked::Seen { .. })), "{done:?}");
            b.never(&["Enter", "page: SENT"]);
        },
    );
}
#[test]
#[ignore = "needs the test programs of SABLE_LAB"]
fn after_a_stop_the_window_is_read_again() {
    stage::run("hands::apps::after_a_stop_the_window_is_read_again", || {
        let b = Bench::new(electron("plain"));
        b.look();
        let line = Arc::new(Line::default());
        let (view, item) = b.item("Message");
        // The stop comes as the letters go in.
        let start = Instant::now();
        let end = typing::WORDS + Duration::from_millis(700);
        let terms = Terms {
            stop: Arc::new(move || start.elapsed() > end),
            ..free()
        };
        let long = "word ".repeat(700);
        let done = type_there(view.id, item.n, &long, None, &line, &terms);
        println!("{done:?} {} ms", start.elapsed().as_millis());
        assert!(matches!(done, Ok(Worked::Stopped { typed }) if typed > 0 && typed < 3500));
        assert!(start.elapsed() < end + Duration::from_millis(300));
        assert_eq!(*line.0.lock().unwrap(), [Ended::Stopped]);
        let again = type_there(view.id, item.n, "x", None, &line, &free());
        assert_eq!(again, Err(Why::Old));
        assert_eq!(line.0.lock().unwrap().len(), 1);
    });
}
