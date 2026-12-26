//! The law of the line, on windows of the test's own and a desktop of its
//! own: no line, no hands.
use super::*;
use crate::stage;
use render::World;

/// The wait for a next step, the way home, and some more on a busy PC.
const GOES: Duration = ms(1600);
type Heard = Arc<Mutex<Vec<(Instant, Option<Ended>)>>>;
fn wear(motion: Motion) -> Wear {
    Wear {
        look: Look::of(World::Gel, Default::default()),
        motion,
        notches: vec![],
        plate: None,
    }
}
/// A line, and what it told the shell. The words are read at once.
fn line(motion: Motion) -> (Arc<Line>, Heard) {
    let heard = Heard::default();
    let to = heard.clone();
    let tell = move |told| {
        let what = match told {
            Told::Takes { said, .. } => {
                let _ = said.send(Instant::now());
                None
            }
            Told::Ended(how) => Some(how),
            Told::Left(_) => return,
        };
        held(&to).push((Instant::now(), what))
    };
    (Arc::new(Line::new(wear(motion), Arc::new(tell))), heard)
}
fn ends(heard: &Heard) -> Vec<Ended> {
    held(heard).iter().filter_map(|h| h.1).collect()
}
/// The windows of lines that anybody could see now, and where they are.
fn lines() -> Vec<(HWND, Rect)> {
    unsafe extern "system" fn each(h: HWND, to: LPARAM) -> windows::core::BOOL {
        let mut class = [0u16; 32];
        let n = GetClassNameW(h, &mut class).max(0) as usize;
        if String::from_utf16_lossy(&class[..n]) == "Sable.Hold" {
            let mut at = RECT::default();
            let _ = GetWindowRect(h, &mut at);
            (*(to.0 as *mut Vec<(HWND, Rect)>)).push((h, rect_of(at)))
        }
        true.into()
    }
    let mut all: Vec<(HWND, Rect)> = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut all as isize)) };
    all.retain(|l| unsafe { IsWindowVisible(l.0) }.as_bool());
    all
}
fn soon(what: impl Fn() -> bool, within: Duration) -> bool {
    let end = Instant::now() + within;
    while !what() {
        if Instant::now() > end {
            return false;
        }
        std::thread::sleep(ms(2))
    }
    true
}
/// What the line is doing, as its own thread says.
fn doing(line: &Line) -> Option<(State, Pose)> {
    let (tx, rx) = channel();
    held(&line.up).as_ref()?.ask(Ask::Look(tx));
    rx.recv_timeout(ms(500)).ok()
}
/// Nothing of it is left: no window, no thread.
fn at_rest(line: &Line) -> bool {
    lines().is_empty() && held(&line.up).as_ref().is_none_or(|u| u.join.is_finished())
}
/// The four windows stand round this one, and nowhere on it.
fn round(window: HWND) -> bool {
    let Some((frame, _, _)) = sight(window) else {
        return false;
    };
    let now = lines();
    let Some(all) = now.iter().map(|l| l.1).reduce(|a, b| Rect {
        l: a.l.min(b.l),
        t: a.t.min(b.t),
        r: a.r.max(b.r),
        b: a.b.max(b.b),
    }) else {
        return false;
    };
    let wide = frame.l - all.l;
    now.len() == 4 && (3..=14).contains(&wide) && all == frame.grown(wide)
}

/// A window of this program, with its own thread to answer for it.
struct Own {
    window: isize,
    thread: u32,
    join: Option<JoinHandle<()>>,
}
impl Own {
    fn new() -> Self {
        let (tx, rx) = channel();
        let join = std::thread::spawn(move || unsafe {
            let h = CreateWindowExW(
                WS_EX_NOACTIVATE,
                windows::core::w!("STATIC"),
                windows::core::w!("Own"),
                WS_OVERLAPPEDWINDOW,
                300,
                200,
                700,
                420,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            tx.send((h.0 as isize, GetCurrentThreadId())).unwrap();
            let mut m = MSG::default();
            while GetMessageW(&mut m, None, 0, 0).as_bool() {
                DispatchMessageW(&m);
            }
            let _ = DestroyWindow(h);
        });
        let (window, thread) = rx.recv().unwrap();
        Self {
            window,
            thread,
            join: Some(join),
        }
    }
    fn at(&self) -> HWND {
        HWND(self.window as _)
    }
    fn says(&self, event: u32) {
        unsafe { NotifyWinEvent(event, self.at(), OBJID_WINDOW.0, 0) }
    }
}
impl Drop for Own {
    fn drop(&mut self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        let _ = self.join.take().unwrap().join();
    }
}

#[test]
fn an_unarmed_program_holds_nothing() {
    if stage::here() {
        return;
    }
    let (line, heard) = line(Motion::Full);
    // Whatever window it is, it is not looked at.
    let any = unsafe { GetDesktopWindow() };
    assert_eq!(line.take(any, "App").err(), Some(Why::Unarmed));
    line.works(any);
    assert!(held(&heard).is_empty() && held(&line.up).is_none());
}

#[test]
fn a_pass_comes_with_the_closed_line_and_goes_with_it() {
    stage::run(
        "hold::tests::a_pass_comes_with_the_closed_line_and_goes_with_it",
        || {
            let app = stage::App::own("plain");
            let window = HWND(app.window as _);
            for motion in [Motion::Full, Motion::Balanced, Motion::Reduced] {
                let (line, heard) = line(motion);
                let asked = Instant::now();
                let pass = line.take(window, "App").unwrap();
                let took = asked.elapsed();
                assert!(pass.valid() && round(window), "{motion:?} {:?}", lines());
                assert_eq!(doing(&line), Some((State::Closed, CLOSED)));
                println!("{motion:?}: closed {} ms after the words", took.as_millis());
                assert!(took < ms(900));
                // The person sees it run round before anything is typed.
                assert!(motion != Motion::Full || took >= LEAD + ROUND);
                pass.end(Ended::Done);
                assert_eq!(ends(&heard), [Ended::Done]);
                assert!(soon(|| at_rest(&line), GOES), "{motion:?} {:?}", lines());
            }
        },
    )
}

/// Test 3 of the study.
#[test]
fn a_touch_ends_the_pass_first_and_opens_the_line_at_once() {
    stage::run(
        "hold::tests::a_touch_ends_the_pass_first_and_opens_the_line_at_once",
        || {
            let app = stage::App::own("plain");
            let window = HWND(app.window as _);
            let (line, heard) = line(Motion::Full);
            let mut worst = Duration::ZERO;
            for _ in 0..8 {
                let pass = line.take(window, "App").unwrap();
                let other = pass.clone();
                let touched = Instant::now();
                pass.end(Ended::Touched);
                assert!(!pass.valid() && !other.valid());
                assert!(soon(|| doing(&line) == Some((State::Open, OPEN)), ms(200)));
                worst = worst.max(touched.elapsed());
                // The person has the keys, and still sees where Sable was.
                assert!(round(window));
            }
            println!(
                "open {:.1} ms after the touch at worst",
                worst.as_secs_f64() * 1e3
            );
            assert!(worst < ms(16));
            assert_eq!(ends(&heard), [Ended::Touched; 8]);
            line.leave();
            assert!(soon(|| at_rest(&line), GOES));
        },
    )
}

#[test]
fn a_stop_is_heard_at_every_moment() {
    stage::run("hold::tests::a_stop_is_heard_at_every_moment", || {
        let app = stage::App::own("plain");
        let window = app.window;
        // While the words are read, while it leads, while it runs, and closed.
        for after in [0, 60, 330, 540, 1000] {
            let heard = Heard::default();
            let to = heard.clone();
            let (began, begun) = channel();
            let line = Arc::new(Line::new(
                wear(Motion::Full),
                Arc::new(move |told| match told {
                    Told::Left(_) => {}
                    Told::Takes { said, .. } => {
                        let _ = began.send(());
                        std::thread::spawn(move || {
                            std::thread::sleep(ms(30));
                            let _ = said.send(Instant::now());
                        });
                    }
                    Told::Ended(how) => held(&to).push((Instant::now(), Some(how))),
                }),
            ));
            let hands = line.clone();
            let taken =
                std::thread::spawn(move || hands.take(HWND(window as _), "App").map(|p| p.valid()));
            begun.recv().unwrap();
            std::thread::sleep(ms(after));
            let stopped = Instant::now();
            line.stop();
            let taken = taken.join().unwrap();
            assert!(stopped.elapsed() < ms(60), "it went on at {after}");
            match after {
                1000 => assert_eq!(taken.ok(), Some(true)),
                _ => assert_eq!(taken.err(), Some(Why::Unshown), "at {after}"),
            }
            assert_eq!(ends(&heard), [Ended::Stopped], "at {after}");
            assert!(soon(|| at_rest(&line), GOES), "at {after}");
        }
    })
}

#[test]
fn where_the_line_cannot_stand_there_is_no_pass() {
    stage::run(
        "hold::tests::where_the_line_cannot_stand_there_is_no_pass",
        || {
            // Nobody said it: the shell is busy or gone.
            let app = stage::App::own("plain");
            let window = HWND(app.window as _);
            let dumb = Line::new(wear(Motion::Full), Arc::new(|_| {}));
            assert_eq!(dumb.take(window, "App").err(), Some(Why::Unshown));
            assert!(held(&dumb.up).is_none(), "a line without the words");
            let (line, heard) = line(Motion::Reduced);
            let mut refused = 0;
            let mut no = |line: &Line| {
                let asked = Instant::now();
                assert_eq!(line.take(window, "App").err(), Some(Why::Unshown));
                assert!(asked.elapsed() < ms(400));
                refused += 1;
                assert_eq!(ends(&heard).len(), refused)
            };
            unsafe {
                let _ = ShowWindow(window, SW_SHOWMINNOACTIVE);
                assert!(soon(|| IsIconic(window).as_bool(), ms(500)));
                no(&line);
                let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
                let _ = ShowWindow(window, SW_HIDE);
                no(&line);
            }
            drop(app);
            no(&line);
            // Whoever asked hears the no from the thread as it ends, and so a
            // moment before it has ended. No line has stood in that time.
            assert!(lines().is_empty());
            let (heard, there) = (Instant::now(), !at_rest(&line));
            assert!(soon(|| at_rest(&line), GOES));
            println!("still ending: {there}, {:?}", heard.elapsed());
        },
    )
}

#[test]
fn a_window_that_goes_takes_the_pass_with_it() {
    stage::run(
        "hold::tests::a_window_that_goes_takes_the_pass_with_it",
        || {
            for way in 0..3 {
                let app = stage::App::own("plain");
                let window = HWND(app.window as _);
                let (line, heard) = line(Motion::Full);
                let pass = line.take(window, "App").unwrap();
                let gone = Instant::now();
                unsafe {
                    match way {
                        0 => drop(ShowWindowAsync(window, SW_SHOWMINNOACTIVE)),
                        1 => drop(ShowWindowAsync(window, SW_HIDE)),
                        _ => drop(app),
                    }
                }
                assert!(soon(|| !pass.valid(), ms(400)), "still valid after {way}");
                println!("way {way}: void after {} ms", gone.elapsed().as_millis());
                assert!(soon(|| lines().is_empty(), ms(100)), "{way}");
                assert_eq!(ends(&heard), [Ended::Stopped]);
                line.leave();
                assert!(soon(|| at_rest(&line), GOES));
            }
        },
    )
}

/// Test 2 of the study, as far as it can be had without a screen: the time
/// from the window's move to the line's.
#[test]
fn it_goes_where_the_window_goes() {
    stage::run("hold::tests::it_goes_where_the_window_goes", || {
        let app = stage::App::own("plain");
        let window = HWND(app.window as _);
        let (line, _) = line(Motion::Full);
        let pass = line.take(window, "App").unwrap();
        let mut took = vec![];
        for n in 0..40i32 {
            // All of them on a screen of 1024 by 768, as GitHub's machines
            // have. The line ends where the screen does.
            let (x, y) = (60 + n * 11 % 300, 60 + n * 7 % 200);
            // Every fourth is a change of size as well.
            let (w, h) = (480 + (n / 4) * 9, 400 + (n / 4) * 5);
            let moved = Instant::now();
            unsafe {
                SetWindowPos(window, None, x, y, w, h, SWP_NOACTIVATE | SWP_NOZORDER).unwrap()
            };
            assert!(soon(|| round(window), ms(300)), "left behind at {n}");
            took.push(moved.elapsed().as_secs_f64() * 1e3);
        }
        took.sort_by(f64::total_cmp);
        println!(
            "behind {:.1} ms in the middle, {:.1} at worst",
            took[20], took[39]
        );
        assert!(took[20] < 17.);
        assert!(pass.valid(), "a move of the app's own is no touch");
        pass.end(Ended::Done);
        assert!(soon(|| at_rest(&line), GOES));
    })
}

#[test]
fn a_dragged_window_has_no_line_until_it_is_let_go() {
    stage::run(
        "hold::tests::a_dragged_window_has_no_line_until_it_is_let_go",
        || {
            let own = Own::new();
            let (line, _) = line(Motion::Full);
            let pass = line.take(own.at(), "App").unwrap();
            own.says(EVENT_SYSTEM_MOVESIZESTART);
            assert!(soon(|| drags(&line) == Some(true), ms(200)));
            // Hands ends the pass at the touch itself. The line that is not
            // seen gives out none either.
            pass.end(Ended::Touched);
            unsafe {
                SetWindowPos(own.at(), None, 90, 90, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE).unwrap();
            }
            own.says(EVENT_SYSTEM_MOVESIZEEND);
            assert!(soon(|| drags(&line) == Some(false), ms(600)));
            assert!(round(own.at()));
            line.stop();
            assert!(soon(|| at_rest(&line), GOES));
        },
    );
    fn drags(line: &Line) -> Option<bool> {
        let (tx, rx) = channel();
        held(&line.up).as_ref()?.ask(Ask::Drags(tx));
        rx.recv_timeout(ms(500)).ok()
    }
}

/// Test 1 of the study: what a picture of the one window holds, which is all
/// that leaves the PC.
#[test]
fn a_picture_of_the_window_holds_no_line() {
    stage::run("hold::tests::a_picture_of_the_window_holds_no_line", || {
        let app = stage::App::own("plain");
        let window = HWND(app.window as _);
        let picture = || unsafe {
            let mut at = RECT::default();
            GetWindowRect(window, &mut at).unwrap();
            let (w, h) = (at.right - at.left, at.bottom - at.top);
            let screen = GetDC(None);
            let dc = CreateCompatibleDC(Some(screen));
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let map =
                CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0).unwrap();
            let old = SelectObject(dc, map.into());
            // With what the compositor drew, as the capture takes it.
            let done = windows::Win32::Storage::Xps::PrintWindow(
                window,
                dc,
                windows::Win32::Storage::Xps::PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT),
            );
            assert!(done.as_bool());
            let px = std::slice::from_raw_parts(bits.cast::<u32>(), (w * h) as usize).to_vec();
            SelectObject(dc, old);
            let _ = DeleteObject(map.into());
            let _ = DeleteDC(dc);
            ReleaseDC(None, screen);
            px
        };
        // The window is there before it has painted: a frame round black. And
        // a picture can catch one control half drawn. So the one to compare
        // with is mostly not black, and the same three times over.
        let end = Instant::now() + ms(3000);
        let before = loop {
            let one = picture();
            let black = one.iter().filter(|p| **p & 0xffffff == 0).count();
            if black < one.len() / 2 && picture() == one && picture() == one {
                break one;
            }
            assert!(Instant::now() < end, "no picture of a painted window");
            std::thread::sleep(ms(20));
        };
        let (line, _) = line(Motion::Full);
        let pass = line.take(window, "App").unwrap();
        // The closed line stands still: were it in one picture, it would be in
        // every one of these.
        assert!(
            (0..5).any(|_| picture() == before),
            "the line is in the picture"
        );
        assert!(pass.valid() && round(window), "it was closed all the while");
        // Nor is any of it the app's: it is nobody's child and nobody's own.
        for (l, _) in lines() {
            unsafe {
                assert!(GetWindow(l, GW_OWNER).unwrap_or_default().is_invalid());
                assert_eq!(GetAncestor(l, GA_PARENT), GetDesktopWindow());
                let style = GetWindowLongW(l, GWL_EXSTYLE) as u32;
                for needs in [WS_EX_TRANSPARENT, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW] {
                    assert!(style & needs.0 != 0)
                }
            }
        }
        // And a click beside the window goes to what is there.
        let (frame, _, _) = sight(window).unwrap();
        for (x, y) in [(frame.l - 2, frame.t + 90), (frame.l + 90, frame.t - 2)] {
            let hit = unsafe { WindowFromPoint(POINT { x, y }) };
            assert!(lines().iter().all(|l| l.0 != hit), "a click met the line");
        }
        pass.end(Ended::Done);
        assert!(soon(|| at_rest(&line), GOES));
    })
}

/// Test 5 of the study: a run of a while, looked at all along.
#[test]
fn the_line_is_there_for_as_long_as_the_pass() {
    stage::run(
        "hold::tests::the_line_is_there_for_as_long_as_the_pass",
        || {
            let app = stage::App::own("plain");
            let window = HWND(app.window as _);
            let (line, _) = line(Motion::Full);
            let pass = line.take(window, "App").unwrap();
            // Another window comes forward and goes, as in a run.
            let end = Instant::now() + Duration::from_secs(3);
            let mut looked = 0;
            while Instant::now() < end {
                assert!(pass.valid() && round(window), "gone after {looked}");
                assert_eq!(doing(&line).map(|d| d.0), Some(State::Closed));
                looked += 1;
                std::thread::sleep(ms(8))
            }
            println!("{looked} looks, each with a closed line");
            assert!(looked > 100);
            drop(line);
            assert!(!pass.valid(), "the line went and left its pass");
            assert!(lines().is_empty());
        },
    )
}

/// Test 4 of the study: Sable ends in the middle of it.
#[test]
fn a_shell_that_is_killed_leaves_no_line_and_no_pass() {
    stage::run(
        "hold::tests::a_shell_that_is_killed_leaves_no_line_and_no_pass",
        || {
            let app = stage::App::own("plain");
            let mut shell = std::process::Command::new(std::env::current_exe().unwrap());
            shell
                .args(["hold::tests::holds", "--exact", "--nocapture", "--ignored"])
                .env("SABLE_HOLDS", app.window.to_string());
            let shell = stage::App::start(shell);
            assert!(round(HWND(app.window as _)));
            assert!(shell.pid != app.pid);
            let killed = Instant::now();
            drop(shell);
            assert!(soon(|| lines().is_empty(), ms(200)), "a line of nobody's");
            println!("gone {} ms after the kill", killed.elapsed().as_millis());
            // The app was never told anything and goes on.
            assert!(sight(HWND(app.window as _)).is_some());
        },
    )
}
#[test]
#[ignore = "started by the test above, on its desktop"]
fn holds() {
    let Ok(window) = std::env::var("SABLE_HOLDS") else {
        return;
    };
    assert!(stage::here());
    let (line, _) = line(Motion::Full);
    let window = HWND(window.parse::<isize>().unwrap() as _);
    let pass = line.take(window, "App").unwrap();
    println!("hwnd={}", lines()[0].0 .0 as isize);
    std::thread::sleep(Duration::from_secs(60));
    drop(pass)
}

#[test]
fn work_without_the_keys_shows_the_stroke_and_gives_no_pass() {
    stage::run(
        "hold::tests::work_without_the_keys_shows_the_stroke_and_gives_no_pass",
        || {
            let app = stage::App::own("plain");
            let window = HWND(app.window as _);
            let (line, heard) = line(Motion::Full);
            line.works(window);
            assert!(soon(|| round(window), ms(500)));
            assert_eq!(doing(&line), Some((State::Quiet, Pose::Stroke(1.))));
            assert!(held(&heard).is_empty(), "nothing is taken, nothing is said");
            // A ring round one of its controls, open where it asks.
            let (frame, _, _) = sight(window).unwrap();
            let control = Rect {
                l: frame.l + 40,
                t: frame.t + 60,
                r: frame.l + 200,
                b: frame.t + 90,
            };
            for asks in [false, true] {
                line.ring(Some((control, asks)));
                assert!(soon(|| lines().len() == 5, ms(400)), "{:?}", lines());
            }
            line.ring(None);
            assert!(soon(|| lines().len() == 4, ms(400)));
            // From there it closes, and opens for a question.
            let pass = line.take(window, "App").unwrap();
            pass.end(Ended::Asked);
            assert!(soon(|| doing(&line) == Some((State::Open, OPEN)), ms(200)));
            // On its way out and wanted again it is whole.
            line.leave();
            std::thread::sleep(ms(60));
            let pass = line.take(window, "App").unwrap();
            assert!(pass.valid() && round(window));
            // Another window: the first has none any more, nor its pass.
            let next = Own::new();
            line.works(next.at());
            assert!(!pass.valid());
            assert!(soon(|| round(next.at()), ms(900)), "{:?}", lines());
            line.leave();
            assert!(soon(|| at_rest(&line), GOES));
        },
    )
}
