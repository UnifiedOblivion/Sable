//! What the design promised of a window, and what it does. One command, about
//! a minute, on a desktop of its own that nobody sees:
//!
//! `cargo test --release --locked -p sable --bin sable -- --ignored
//! --nocapture lab_of_the_window`
//!
//! The folders are made under the system's temporary one and go again.
use super::{stage::*, *};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use windows::{
    core::{PCWSTR, PWSTR},
    Win32::System::Threading::*,
};

mod pictures;
mod preview;

#[link(name = "kernel32")]
extern "system" {
    fn QueryProcessCycleTime(process: HANDLE, cycles: *mut u64) -> i32;
    fn QueryThreadCycleTime(thread: HANDLE, cycles: *mut u64) -> i32;
    fn GetModuleHandleExW(flags: u32, of: usize, module: *mut usize) -> i32;
    fn GetModuleFileNameW(module: usize, name: *mut u16, len: u32) -> u32;
}
#[link(name = "ntdll")]
extern "system" {
    fn NtQueryInformationThread(t: HANDLE, what: i32, to: *mut usize, n: u32, r: *mut u32) -> i32;
}
/// The library a thread begins in, and what it was called.
fn begins_in(thread: u32) -> String {
    let (mut at, mut module, mut name) = (0, 0, [0; 260]);
    unsafe {
        let Ok(t) = OpenThread(THREAD_QUERY_INFORMATION, false, thread) else {
            return "gone".into();
        };
        let t = OwnedHandle::from_raw_handle(t.0);
        let t = HANDLE(t.as_raw_handle());
        NtQueryInformationThread(
            t,
            9,
            &mut at,
            size_of::<usize>() as u32,
            std::ptr::null_mut(),
        );
        // By an address in it, without holding it.
        GetModuleHandleExW(6, at, &mut module);
        let n = GetModuleFileNameW(module, name.as_mut_ptr(), 260) as usize;
        let file = String::from_utf16_lossy(&name[..n]);
        let called = GetThreadDescription(t).map(|s| s.to_string().unwrap_or_default());
        let file = file.rsplit('\\').next().unwrap_or_default();
        format!("{file}+{:x} {:?}", at - module, called.unwrap_or_default())
    }
}
/// Processor cycles in a second, by which cycles become time.
pub fn cycles_a_second() -> f64 {
    let spin = || {
        let (mut a, mut b) = (0, 0);
        let from = std::time::Instant::now();
        unsafe {
            QueryThreadCycleTime(GetCurrentThread(), &mut a);
            while from.elapsed() < Duration::from_millis(60) {
                std::hint::spin_loop()
            }
            QueryThreadCycleTime(GetCurrentThread(), &mut b);
        }
        (b - a) as f64 / from.elapsed().as_secs_f64()
    };
    (0..3).map(|_| spin()).fold(0., f64::max)
}
pub fn spent() -> u64 {
    let mut n = 0;
    unsafe { QueryProcessCycleTime(GetCurrentProcess(), &mut n) };
    n
}
/// `n` empty files of a few types, made by several hands.
fn crowd(name: &str, n: usize) -> Scratch {
    let dir = Scratch::new(name);
    let endings = ["txt", "png", "docx", "zip", "rs", "mp3", "pdf", "json"];
    std::thread::scope(|s| {
        for hand in 0..8 {
            let path = &dir.0;
            s.spawn(move || {
                for i in (hand..n).step_by(8) {
                    let word = ["Report", "photo", "Übersicht", "notes"][i % 4];
                    let name = format!("{word} {i} of the year.{}", endings[i % 8]);
                    std::fs::File::create(path.join(name)).unwrap();
                }
            });
        }
    });
    dir
}
struct Row {
    what: String,
    promise: String,
    result: String,
    kept: Option<bool>,
}
#[derive(Default)]
struct Table(Vec<Row>);
impl Table {
    fn row(&mut self, what: &str, promise: &str, result: String, kept: impl Into<Option<bool>>) {
        self.0.push(Row {
            what: what.into(),
            promise: promise.into(),
            result,
            kept: kept.into(),
        })
    }
    /// A time in milliseconds against the most it may be.
    fn time(&mut self, what: &str, most: f64, ms: f64) {
        self.row(
            what,
            &format!("{most} ms"),
            format!("{ms:.1} ms"),
            ms <= most,
        )
    }
    fn print(&self) {
        println!("\n| | Promise | Result | |\n|---|---|---|---|");
        for r in &self.0 {
            let mark = match r.kept {
                Some(true) => "kept",
                Some(false) => "NOT KEPT",
                None => "",
            };
            println!("| {} | {} | {} | {mark} |", r.what, r.promise, r.result)
        }
    }
}
/// Show a folder in the first window. The milliseconds until it is drawn.
fn go(path: &Path) -> f64 {
    let from = now();
    manager(|m| {
        let hwnd = m.windows[0].hwnd;
        m.windows[0].files.now = from;
        m.windows[0].files.show(path, vec![]);
        m.serve(hwnd)
    });
    // Its first picture is the one after it was read.
    assert!(until(20_000, |m| {
        let w = &m.windows[0];
        let there = w.files.pane().path == path && w.files.pane().folder.is_some();
        there && w.files.pane().going.is_none() && w.drawn > from && !w.dirty
    }));
    (manager(|m| m.windows[0].log.last().unwrap().1).unwrap() - from) * 1000.
}
/// The middle of some tries, so that one hiccup of the PC is not the result.
fn middle_of(mut all: Vec<f64>) -> f64 {
    all.sort_by(f64::total_cmp);
    all[all.len() / 2]
}
/// Do something to a scrolled window again and again. What each picture took
/// in milliseconds, how far apart they were, the share of one core, and how
/// many pictures lacked an icon.
fn scroll(
    seconds: f64,
    hz: f64,
    mut act: impl FnMut(&mut Manager, f64),
) -> (Vec<f64>, Vec<f64>, f64, usize) {
    manager(|m| m.windows[0].log.clear());
    let (from, cycles) = (now(), spent());
    let mut blank = 0;
    until((seconds * 1000.) as u64, |m| {
        act(m, now() - from);
        let drawn = m.windows[0].log.len();
        if drawn > 0 {
            blank += usize::from(!m.windows[0].files.missing().0.is_empty())
        }
        false
    });
    let share = (spent() - cycles) as f64 / hz / (now() - from);
    let log = manager(|m| std::mem::take(&mut m.windows[0].log)).unwrap();
    let took = log.iter().map(|(a, b)| (b - a) * 1000.).collect();
    let apart = log.windows(2).map(|w| (w[1].0 - w[0].0) * 1000.).collect();
    (took, apart, share * 100., blank)
}
fn report_scroll(t: &mut Table, what: &str, r: (Vec<f64>, Vec<f64>, f64, usize)) {
    let (mut took, mut apart, share, blank) = r;
    took.sort_by(f64::total_cmp);
    apart.sort_by(f64::total_cmp);
    let part = |v: &[f64], p: f64| v[((v.len() - 1) as f64 * p) as usize];
    let frame = 1000. / 144.;
    // Drawn for too long, or begun a refresh too late while one followed the
    // other. A busy PC does the second to every program.
    let long = took.iter().filter(|t| **t > frame).count();
    let steady = part(&apart, 0.5) < frame * 1.5;
    let gaps = apart.iter().filter(|t| steady && **t > frame * 1.5).count();
    println!(
        "{what}: {} pictures, drawn in {:.2} ms, 99 of 100 in {:.2}, the longest {:.2}; apart {:.2}, 99 of 100 {:.2}, the most {:.2}; {share:.1}% of a core; {blank} looks without an icon",
        took.len(),
        part(&took, 0.5),
        part(&took, 0.99),
        part(&took, 1.),
        part(&apart, 0.5),
        part(&apart, 0.99),
        part(&apart, 1.),
    );
    t.row(
        what,
        "no late picture",
        format!(
            "{long} of {} drawn for over {frame:.1} ms, {gaps} refreshes missed",
            took.len()
        ),
        long + gaps == 0,
    );
    t.row(
        &format!("{what}, one core"),
        "20%",
        format!("{share:.1}%"),
        share <= 20.,
    )
}
/// Turn the wheel as a hand does: a notch, or parts of one, at a moment.
fn wheel(m: &mut Manager, turn: f32) {
    let w = &mut m.windows[0];
    w.files.now = now();
    w.files.pointer = Some((600., 400.));
    w.files.wheel(turn, 3., Default::default());
    w.dirty = true;
    m.touched = now()
}

#[test]
#[ignore = "Takes a minute. Run by name, in a release build"]
fn lab_of_the_window() {
    let hz = cycles_a_second();
    let mut t = Table::default();
    let began = std::time::Instant::now();
    let folders = [
        crowd("small", 40),
        crowd("ten", 10_000),
        crowd("hundred", 100_000),
    ];
    println!("folders made in {:.1} s", began.elapsed().as_secs_f64());
    on_stage(|| {
        let [small, ten, hundred] = folders.each_ref().map(|f| f.0.clone());
        open(&small, Preferences::default());
        assert!(until(5000, is_there));
        // The processor first, while there is no card yet.
        go(&hundred);
        let warp = scroll(1.5, hz, |m, _| wheel(m, 0.4));
        report_scroll(&mut t, "Scroll 100,000 before the card is there", warp);
        let card = Card::new(false).unwrap();
        manager(|m| m.hand_over(card).unwrap());

        // A second window in a process that is there: what a click costs when
        // one is kept ready.
        let ready: Vec<f64> = (0..5)
            .map(|_| {
                let from = now();
                let hwnd = manager(|m| m.ask(Ask::Folder(small.clone())).unwrap()).unwrap();
                let shown = |m: &mut Manager| m.windows.last().unwrap().waits.is_none();
                assert!(until(5000, shown));
                let ms = (manager(|m| m.windows.last().unwrap().log[0].1).unwrap() - from) * 1000.;
                unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap() };
                assert!(until(5000, |m| m.windows.len() == 1));
                ms
            })
            .collect();
        t.time(
            "A small folder in a new window, process there",
            50.,
            middle_of(ready),
        );
        let turns = |path: &Path| {
            middle_of(
                (0..7)
                    .map(|_| {
                        go(&small);
                        go(path)
                    })
                    .collect(),
            )
        };
        t.time("Open 10,000 files", 15., turns(&ten));
        t.time("Open 100,000 files", 100., turns(&hundred));

        go(&hundred);
        let mut last = 0.;
        let r = scroll(3., hz, |m, at| {
            // Ten notches a second, down and up again.
            if at - last >= 0.1 {
                last = at;
                wheel(m, if at < 2. { 1. } else { -1. })
            }
        });
        report_scroll(&mut t, "Scroll 100,000 by the wheel", r);
        let r = scroll(3., hz, |m, at| wheel(m, if at < 1.5 { 0.3 } else { -0.3 }));
        report_scroll(&mut t, "Scroll 100,000 by touchpad", r);
        let mut down = 0.;
        let r = scroll(3., hz, |m, at| {
            if at - down >= 1. / 30. {
                down = at;
                let w = &mut m.windows[0];
                w.files.now = now();
                w.files
                    .key(::files::Key::PageDown, Default::default(), true);
                w.dirty = true;
                m.touched = now()
            }
        });
        report_scroll(&mut t, "Page through 100,000 by keys", r);
        let r = scroll(3., hz, |m, at| {
            let w = &mut m.windows[0];
            w.files.now = now();
            let Some(thumb) = w.files.layout.panes[0].thumb else {
                return;
            };
            if at < 0.1 && !w.files.is_held() {
                let at = (thumb.x + 2., thumb.mid());
                w.files
                    .down(::files::Button::Left, at, 1, Default::default())
            } else {
                let list = w.files.layout.panes[0].list;
                let part = (at * 1.3).sin().abs() as f32;
                w.files
                    .moved((thumb.x, list.y + list.h * part), Default::default())
            }
            w.dirty = true;
            m.touched = now()
        });
        report_scroll(&mut t, "Drag the bar over 100,000", r);
        manager(|m| m.windows[0].files.let_loose());

        // Letter by letter, each with its own picture. Nobody types two in
        // one refresh, and the second would wait for the display.
        let mut letters = vec![];
        for word in ["report 7", "übers", "*5?.png"] {
            manager(|m| m.windows[0].files.act(::files::Deed::Filter));
            for c in word.chars() {
                settle(20);
                let ms = manager(|m| {
                    let from = now();
                    m.windows[0].files.letter(c);
                    m.draw(0).unwrap();
                    (now() - from) * 1000.
                });
                letters.push(ms.unwrap())
            }
            manager(|m| {
                m.windows[0]
                    .files
                    .key(::files::Key::Escape, Default::default(), false)
            });
        }
        let most = letters.iter().copied().fold(0., f64::max);
        println!("each letter: {letters:.1?}");
        t.time("Filter 100,000 names on a key, the longest", 6.9, most);
        let sort = |by| {
            let from = now();
            manager(|m| {
                let hwnd = m.windows[0].hwnd;
                m.windows[0].files.act(::files::Deed::Sort(by));
                m.serve(hwnd)
            });
            assert!(until(5000, |m| {
                let w = &m.windows[0];
                w.files.pane().folder.as_ref().unwrap().sort.by == by && w.drawn > from && !w.dirty
            }));
            (now() - from) * 1000.
        };
        let sorts = [listing::By::Size, listing::By::Kind, listing::By::Modified].map(sort);
        t.row(
            "Sort 100,000 by size, type and date",
            "",
            format!("{:.0}, {:.0} and {:.0} ms", sorts[0], sorts[1], sorts[2]),
            None,
        );
        leave()
    });
    for (n, most) in [(1, 30.), (10, 60.)] {
        let r = child(&folders[0].0, n);
        t.time(
            &format!("Start of a process to a whole window, {n}"),
            100.,
            r.shown,
        );
        for (when, mib) in [
            ("just drawn", r.most),
            ("in use, a second later", r.drawn),
            ("while the card draws", r.used),
            ("at rest", r.memory),
        ] {
            t.row(
                &format!("{n} windows {when}, private memory"),
                &format!("{most} MiB"),
                format!("{mib:.1} MiB"),
                mib <= most,
            )
        }
        t.row(
            &format!("{n} windows at rest for 4 s"),
            "no wakes of our own",
            format!("{} threads ran, {:.2} ms in all", r.woke, r.cpu),
            r.woke == 0,
        )
    }
    t.print();
    println!("\n{:.0} s in all", began.elapsed().as_secs_f64())
}
/// What a key costs in the filter of 100,000 files, by its two parts, and how
/// long the folder takes to open: the least and the middle of many, for a PC
/// that has other work as well.
///
/// `sable-….exe files_window::lab::lab_of_a_key --exact --ignored --nocapture`
#[test]
#[ignore = "Takes a quarter of a minute. Run by name, in a release build"]
fn lab_of_a_key() {
    let folders = [crowd("key-small", 40), crowd("key-hundred", 100_000)];
    let least = |all: &[f64]| all.iter().copied().fold(f64::MAX, f64::min);
    on_stage(|| {
        let [small, hundred] = folders.each_ref().map(|f| f.0.clone());
        open(&small, Preferences::default());
        assert!(until(5000, is_there));
        let card = Card::new(false).unwrap();
        manager(|m| m.hand_over(card).unwrap());
        let opened: Vec<f64> = (0..15)
            .map(|_| {
                go(&small);
                go(&hundred)
            })
            .collect();
        println!(
            "open 100,000: least {:.1} ms, middle {:.1}",
            least(&opened),
            middle_of(opened.clone())
        );
        for word in ["report 7", "übers", "*5?.png"] {
            let n = word.chars().count();
            let mut all = vec![(vec![], vec![]); n];
            for _ in 0..12 {
                manager(|m| m.windows[0].files.act(::files::Deed::Filter));
                for (c, (sought, drawn)) in word.chars().zip(&mut all) {
                    settle(10);
                    let took = manager(|m| {
                        let from = now();
                        m.windows[0].files.letter(c);
                        let found = now();
                        m.draw(0).unwrap();
                        [found - from, now() - found]
                    });
                    let [a, b] = took.unwrap().map(|s| s * 1000.);
                    sought.push(a);
                    drawn.push(b)
                }
                manager(|m| {
                    let w = &mut m.windows[0];
                    w.files.key(::files::Key::Escape, Default::default(), false)
                });
            }
            for (c, (sought, drawn)) in word.chars().zip(all) {
                println!(
                    "{word:?} {c:?}: found in {:.2} ms ({:.2}), drawn in {:.2} ({:.2})",
                    least(&sought),
                    middle_of(sought.clone()),
                    least(&drawn),
                    middle_of(drawn.clone())
                )
            }
        }
        leave()
    })
}

struct Told {
    shown: f64,
    /// Private memory when all windows were just drawn, a second later, while
    /// the card draws a long movement, and at rest.
    most: f64,
    drawn: f64,
    used: f64,
    memory: f64,
    woke: usize,
    cpu: f64,
}
/// The windows in a process of their own, on a desktop of the same kind.
fn child(folder: &Path, n: usize) -> Told {
    let exe = std::env::current_exe().unwrap();
    let out = folder.with_extension(format!("told-{n}"));
    let line = format!(
        "\"{}\" --exact files_window::lab::the_windows_of_a_process --ignored --nocapture --test-threads=1\0",
        exe.display()
    );
    let mut line: Vec<u16> = line.encode_utf16().collect();
    let vars = [
        ("SABLE_LAB_FOLDER", folder.as_os_str().to_owned()),
        ("SABLE_LAB_OUT", out.as_os_str().to_owned()),
        ("SABLE_LAB_WINDOWS", n.to_string().into()),
    ];
    vars.iter().for_each(|(k, v)| std::env::set_var(k, v));
    let mut info = PROCESS_INFORMATION::default();
    let start = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    unsafe {
        CreateProcessW(
            PCWSTR::null(),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_NO_WINDOW,
            None,
            PCWSTR::null(),
            &start,
            &mut info,
        )
        .unwrap();
        let process = OwnedHandle::from_raw_handle(info.hProcess.0);
        let _thread = OwnedHandle::from_raw_handle(info.hThread.0);
        let handle = HANDLE(process.as_raw_handle());
        if WaitForSingleObject(handle, 30_000) != WAIT_OBJECT_0 {
            let _ = TerminateProcess(handle, 1);
            panic!("the windows of the other process did not end")
        }
    }
    let told = std::fs::read_to_string(&out).expect("the other process says what it saw");
    std::fs::remove_file(&out).unwrap();
    let mut all = told.split(' ').map(|v| v.parse::<f64>().unwrap());
    let mut next = || all.next().unwrap();
    Told {
        shown: next(),
        most: next(),
        drawn: next(),
        used: next(),
        memory: next(),
        woke: next() as usize,
        cpu: next(),
    }
}
/// The threads of this process and what each has used.
fn threads() -> Vec<(u32, u64)> {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    let mut all = vec![];
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0).unwrap();
        let snap = OwnedHandle::from_raw_handle(snap.0);
        let snap = HANDLE(snap.as_raw_handle());
        let mut e = THREADENTRY32 {
            dwSize: size_of::<THREADENTRY32>() as u32,
            ..Default::default()
        };
        let mut more = Thread32First(snap, &mut e);
        while more.is_ok() {
            if e.th32OwnerProcessID == GetCurrentProcessId() {
                if let Ok(t) = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, false, e.th32ThreadID) {
                    let t = OwnedHandle::from_raw_handle(t.0);
                    let mut n = 0;
                    QueryThreadCycleTime(HANDLE(t.as_raw_handle()), &mut n);
                    all.push((e.th32ThreadID, n))
                }
            }
            more = Thread32Next(snap, &mut e)
        }
    }
    all
}
#[test]
#[ignore = "Started by the lab"]
fn the_windows_of_a_process() {
    let (Some(folder), Ok(out)) = (
        std::env::var_os("SABLE_LAB_FOLDER"),
        std::env::var("SABLE_LAB_OUT"),
    ) else {
        return;
    };
    let folder = PathBuf::from(folder);
    let n: usize = std::env::var("SABLE_LAB_WINDOWS").unwrap().parse().unwrap();
    let hz = cycles_a_second();
    // Where the memory goes, for whoever runs this by hand.
    let step = |what: &str| {
        let s = Stats::read().unwrap();
        println!(
            "{what}: {:.1} MiB private, {:.1} in use",
            s.private_mib, s.ws_mib
        );
        s.private_mib
    };
    step("before anything");
    let told = on_stage(|| {
        let late = process_age_ms().unwrap();
        let from = now();
        open(&folder, Preferences::default());
        assert!(until(5000, is_there));
        step("one window, drawn by the processor");
        // What a picture costs, and what of it is waited for.
        let picture = |who: &str| {
            manager(|m| m.windows[0].log.clear());
            let cycles = spent();
            assert!(until(8000, |m| {
                m.windows[0].dirty = true;
                m.windows[0].log.len() >= 200
            }));
            let log = manager(|m| std::mem::take(&mut m.windows[0].log)).unwrap();
            let took = log.iter().rev().take(200).map(|(a, b)| (b - a) * 1000.);
            println!(
                "a picture by {who}: {:.2} ms for the window, {:.2} ms of processor time",
                middle_of(took.collect()),
                (spent() - cycles) as f64 / hz * 1000. / 200.
            );
        };
        let shown = manager(|m| m.windows[0].log[0].1).unwrap();
        // What the test needs before it opens a window is not the window's.
        let shown = (shown - from) * 1000. + late.min(20.);
        picture("the processor");
        for _ in 1..n {
            manager(|m| m.ask(Ask::Folder(folder.clone())).unwrap());
        }
        let still = |m: &mut Manager| m.windows.iter().all(|w| w.waits.is_none() && !w.dirty);
        until(8000, still);
        // One of them has the keyboard, as Windows would have it.
        manager(|m| {
            for w in m.windows.iter_mut().rev().skip(1) {
                (w.files.active, w.dirty) = (false, true)
            }
        });
        until(8000, still);
        let most = step("all windows, just drawn");
        settle((DRAWN * 1000.) as u64 + 200);
        let drawn = step("all windows, a second later");
        // What it costs to draw again after that, for the window in use.
        for (what, sheets, device) in [
            ("as it is", false, false),
            ("without the sheets", true, false),
            ("after a trim of the device", false, true),
            ("without both", true, true),
        ] {
            let mut all = vec![];
            for _ in 0..20 {
                manager(|m| {
                    if sheets {
                        m.windows[0].screen.trim()
                    }
                    if device {
                        m.engine.trim()
                    }
                    m.windows[0].log.clear();
                    m.windows[0].dirty = true
                });
                assert!(until(2000, |m| !m.windows[0].log.is_empty()));
                let (a, b) = manager(|m| m.windows[0].log[0]).unwrap();
                all.push((b - a) * 1000.)
            }
            println!("the next picture {what}: {:.2} ms", middle_of(all))
        }
        manager(|m| m.windows.iter_mut().for_each(|w| w.files.active = true));
        // Something moves for long enough, and the card takes over.
        manager(|m| m.turns.cards = true);
        assert!(until(8000, |m| {
            m.windows[0].dirty = true;
            !m.engine.warp
        }));
        picture("the card");
        let used = step("in use, drawn by the card");
        // The threads that found the icons end by themselves.
        settle(5500);
        // Half a minute without a touch, without the waiting.
        manager(|m| {
            m.turns.calm_down();
            m.touched = now() - REST
        });
        assert!(until(8000, |m| m.rested && m.engine.warp));
        settle(3000);
        step("at rest, with the processor again");
        let me = unsafe { GetCurrentThreadId() };
        // For whoever wants to see when something still runs.
        if let Ok(seconds) = std::env::var("SABLE_LAB_REST") {
            let mut was = threads();
            for s in 0..seconds.parse().unwrap() {
                unsafe {
                    MsgWaitForMultipleObjectsEx(None, 1000, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
                };
                let now = threads();
                for (id, n) in now.iter().filter(|t| t.0 != me && !was.contains(t)) {
                    let old = was.iter().find(|t| t.0 == *id).map(|t| t.1);
                    let ms = (n - old.unwrap_or(0)) as f64 / hz * 1000.;
                    println!("second {s}: {} ran {ms:.2} ms", begins_in(*id))
                }
                was = now
            }
        }
        let (before, mut woke, mut cpu) = (threads(), 0, 0.);
        // This thread sleeps as `turn` does when nothing is due.
        let (due, until) = manager(|m| m.plan()).unwrap();
        assert!(due.is_empty(), "a window at rest wants to be drawn");
        println!("the next thing is due in {:?} s", until.map(|u| u - now()));
        unsafe {
            MsgWaitForMultipleObjectsEx(None, 4000, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        }
        for (id, now) in threads() {
            let was = before.iter().find(|t| t.0 == id).map_or(0, |t| t.1);
            if id != me && now != was {
                woke += 1;
                cpu += (now - was) as f64 / hz * 1000.
            }
        }
        let memory = Stats::read().unwrap().private_mib;
        leave();
        format!("{shown} {most} {drawn} {used} {memory} {woke} {cpu}")
    });
    std::fs::write(out, told).unwrap()
}
