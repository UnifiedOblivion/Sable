//! Where the time of a start, the memory of a window and the work of a
//! picture go. Each in a process of its own, some seconds long:
//!
//! `sable-….exe files_window::weigh::the_start --exact --ignored --nocapture`
use super::{lab, stage::*, *};
use std::collections::BTreeMap;
use windows::Win32::System::Memory::*;

/// What of this process' memory nobody else can use, in MiB, by whom it is
/// held.
fn held() -> (f64, BTreeMap<&'static str, f64>, Vec<(usize, String)>) {
    let mut all = BTreeMap::new();
    let mut blocks: BTreeMap<usize, (usize, usize, bool, PAGE_PROTECTION_FLAGS)> = BTreeMap::new();
    let mib = |n: usize| n as f64 / (1 << 20) as f64;
    let mut heaps = vec![HANDLE::default(); 256];
    unsafe {
        let n = GetProcessHeaps(&mut heaps) as usize;
        let mut in_heaps = 0;
        for heap in &heaps[..n] {
            let mut s = HEAP_SUMMARY {
                cb: size_of::<HEAP_SUMMARY>() as u32,
                ..Default::default()
            };
            if HeapSummary(*heap, 0, &mut s).as_bool() {
                in_heaps += s.cbCommitted
            }
        }
        all.insert("heaps", mib(in_heaps));
        let mut at = 0usize;
        let mut info = MEMORY_BASIC_INFORMATION::default();
        let size = size_of::<MEMORY_BASIC_INFORMATION>();
        while VirtualQuery(Some(at as _), &mut info, size) != 0 {
            let to = info.BaseAddress as usize + info.RegionSize;
            if info.State == MEM_COMMIT {
                let base = info.AllocationBase as usize;
                if info.Type == MEM_PRIVATE {
                    let b = blocks.entry(base).or_insert((0, 0, false, info.Protect));
                    b.0 += info.RegionSize;
                    b.2 |= info.Protect.contains(PAGE_GUARD);
                } else if info.Type == MEM_IMAGE
                    && (info.Protect == PAGE_READWRITE || info.Protect == PAGE_EXECUTE_READWRITE)
                {
                    *all.entry("written parts of programs").or_default() += mib(info.RegionSize)
                }
            }
            if let Some(b) = blocks.get_mut(&(info.AllocationBase as usize)) {
                b.1 = to - info.AllocationBase as usize
            }
            if to <= at {
                break;
            }
            at = to
        }
    }
    let mut large = vec![];
    for (base, (committed, whole, guard, protect)) in &blocks {
        // A stack ends in a page that nobody may touch.
        let kind = if *guard && *whole <= 9 << 20 {
            "stacks"
        } else if protect.contains(PAGE_EXECUTE_READ) || protect.contains(PAGE_EXECUTE_READWRITE) {
            "code made while running"
        } else {
            "blocks, with those of heaps"
        };
        *all.entry(kind).or_default() += mib(*committed);
        if *committed >= 256 << 10 {
            large.push((
                *committed,
                format!(
                    "{base:x} {:.2} of {:.2} {:x}",
                    mib(*committed),
                    mib(*whole),
                    protect.0
                ),
            ))
        }
    }
    large.sort_by_key(|l| std::cmp::Reverse(l.0));
    (Stats::read().unwrap().private_mib, all, large)
}
struct Steps {
    from: f64,
    cycles: u64,
    hz: f64,
    mib: f64,
}
impl Steps {
    fn new() -> Self {
        let hz = lab::cycles_a_second();
        println!(
            "{:<44} {:>8} {:>8} {:>8} {:>8}",
            "", "ms", "ms core", "MiB +", "MiB"
        );
        Self {
            from: now(),
            cycles: lab::spent(),
            hz,
            mib: Stats::read().unwrap().private_mib,
        }
    }
    fn step(&mut self, what: &str) {
        let (at, cycles) = (now(), lab::spent());
        let mib = Stats::read().unwrap().private_mib;
        println!(
            "{what:<44} {:>8.1} {:>8.1} {:>8.1} {mib:>8.1}",
            (at - self.from) * 1000.,
            (cycles - self.cycles) as f64 / self.hz * 1000.,
            mib - self.mib,
        );
        (self.from, self.cycles, self.mib) = (now(), lab::spent(), mib)
    }
}
pub fn say(what: &str) {
    let (mib, all, large) = held();
    println!("\n{what}: {mib:.1} MiB");
    for (kind, n) in all {
        println!("  {kind}: {n:.1}")
    }
    for (_, block) in large.iter().take(14) {
        println!("    {block}")
    }
    println!()
}

/// What one picture costs while a long folder is scrolled, by who draws it,
/// and how the card takes over in the middle of that.
#[test]
#[ignore = "Prints what a picture costs. Run by name, in a release build"]
fn a_picture() {
    let full = Scratch::new("full");
    (0..2000).for_each(|i| drop(full.file(&format!("a file with a name {i}.txt"))));
    let hz = lab::cycles_a_second();
    on_stage(|| {
        // Scroll for a while. Every picture of it: when it was begun, and
        // how long it took this thread until the next could begin.
        let moved = |seconds: f64| {
            manager(|m| m.windows[0].log.clear());
            let (from, cycles) = (now(), lab::spent());
            until(9000, |m| {
                let w = &mut m.windows[0];
                w.files.now = now();
                w.files.pointer = Some((600., 400.));
                w.files.wheel(0.3, 3., Default::default());
                w.dirty = true;
                now() - from > seconds
            });
            let core = (lab::spent() - cycles) as f64 / hz * 1000.;
            let log = manager(|m| std::mem::take(&mut m.windows[0].log)).unwrap();
            (log, core, from)
        };
        let cost = |what: &str| {
            settle(150);
            let (log, core, _) = moved(0.7);
            let took: f64 = log.iter().map(|(a, b)| (b - a) * 1000.).sum();
            println!(
                "{what:<40} {:>4} pictures, {:>5.2} ms here, {:>5.2} ms of processor time",
                log.len(),
                took / log.len() as f64,
                core / log.len() as f64
            );
        };
        for (name, style, material) in [
            ("glass", InterfaceStyle::Sable, Material::LiquidGlass),
            ("graphite", InterfaceStyle::Sable, Material::Graphite),
            ("dither", InterfaceStyle::Dither, Material::PureObsidian),
            ("focus", InterfaceStyle::Focus, Material::PureObsidian),
        ] {
            let only = std::env::var("SABLE_LAB_ONLY").unwrap_or_default();
            if !only.is_empty() && !only.contains(name) {
                continue;
            }
            let prefs = Preferences {
                interface_style: style,
                material,
                ..Default::default()
            };
            open(&full.0, prefs);
            assert!(until(5000, is_there));
            cost(&format!("{name}, processor"));
            settle(200);
            manager(|m| m.turns.cards = true);
            let (log, _, from) = moved(1.2);
            assert!(manager(|m| !m.engine.warp).unwrap(), "no card came");
            let mut late: Vec<_> = log
                .windows(2)
                .map(|w| ((w[1].0 - w[0].0) * 1000., (w[0].0 - from) * 1000.))
                .collect();
            late.sort_by(|a, b| b.0.total_cmp(&a.0));
            let late: Vec<_> = late[..8]
                .iter()
                .map(|(ms, at)| format!("{ms:.1} at {at:.0}"))
                .collect();
            println!(
                "{name}, the card takes over: {} pictures, furthest apart in ms: {}",
                log.len(),
                late.join(", ")
            );
            let steps = manager(|m| std::mem::take(&mut m.turns.steps)).unwrap();
            let steps: Vec<_> = steps.iter().map(|s| format!("{:.1}", s * 1000.)).collect();
            println!("    its steps took {} ms", steps.join(", "));
            cost(&format!("{name}, card"));
            leave()
        }
    })
}

/// The first windows of a process that waited for them, with and without a
/// look at everything beforehand.
#[test]
#[ignore = "Prints what the first window costs. Run by name, in a release build"]
fn the_first_window() {
    let before = Scratch::new("before");
    // Each window shows another folder. A program has an icon of its own,
    // which has to be found for every one of them.
    let own = std::env::var("SABLE_LAB_OWN").is_ok();
    let dirs = ["first", "second", "third"].map(Scratch::new);
    for (dir, i) in dirs.iter().flat_map(|d| (0..40).map(move |i| (d, i))) {
        let fifth = if own { "exe" } else { "xlsx" };
        let ending = ["txt", "png", "docx", "zip", fifth, "mp3", "pdf"][i % 7];
        dir.file(&format!("a file {i}.{ending}"));
    }
    before.file("a file.exe");
    on_stage(|| {
        let mut s = Steps::new();
        let mut m = Manager::new(None, Post::new().unwrap()).unwrap();
        m.show = SW_SHOWNA;
        m.turns.cards = false;
        m.dress(None);
        s.step("the process");
        if std::env::var("SABLE_LAB_WARM").is_ok() {
            m.warm_up(before.0.clone()).unwrap();
            MANAGER.set(Some(m));
            assert!(until(5000, |m| m.windows.is_empty()));
            s.step("the look at everything");
            settle(4800);
            s.step("until its threads have ended")
        } else {
            MANAGER.set(Some(m));
            settle(300);
            s.step("a moment later")
        }
        for (n, dir) in dirs.iter().enumerate() {
            let from = now();
            let hwnd = manager(|m| m.ask(Ask::Folder(dir.0.clone())).unwrap()).unwrap();
            assert!(until(5000, |m| m.windows[0].waits.is_none()));
            let done = manager(|m| m.windows[0].log[0].1).unwrap();
            let blank = manager(|m| m.windows[0].files.missing().1.len()).unwrap();
            println!(
                "window {}: {:.1} ms, {blank} kinds of icon came later",
                n + 1,
                (done - from) * 1000.
            );
            s.step("    of it");
            settle(200);
            unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap() };
            assert!(until(5000, |m| m.windows.is_empty()));
            s.step("    closed")
        }
        MANAGER.take();
    })
}

/// A folder of a million files, which `SABLE_LAB_MILLION` names. Making one
/// takes minutes, so it is made elsewhere.
#[test]
#[ignore = "Needs a folder that is made beforehand. Run by name, in a release build"]
fn a_million_files() {
    let Some(folder) = std::env::var_os("SABLE_LAB_MILLION").map(PathBuf::from) else {
        return;
    };
    let small = Scratch::new("small");
    small.file("a file.txt");
    on_stage(|| {
        let hwnd = open(&small.0, Preferences::default());
        assert!(until(5000, is_there));
        settle(300);
        let mut s = Steps::new();
        let first = |m: &mut Manager| {
            let (w, log) = (&m.windows[0], &m.windows[0].log);
            let rows = w.files.pane().folder.as_ref().map_or(0, |f| f.rows.len());
            (w.files.pane().path == folder && rows > 0 && !w.dirty).then(|| log.last().unwrap().1)
        };
        for n in 0..3 {
            manager(|m| m.windows[0].log.clear());
            let from = now();
            manager(|m| {
                m.windows[0].files.now = from;
                m.windows[0].files.show(&folder, vec![]);
                m.serve(hwnd)
            });
            let (mut seen, mut most) = (0., 0);
            assert!(until(60_000, |m| {
                if let Some(at) = first(m).filter(|_| seen == 0.) {
                    seen = at - from
                }
                let f = m.windows[0].files.pane();
                most = f.folder.as_ref().map_or(0, |f| f.list.len());
                seen > 0. && f.going.is_none() && !m.windows[0].dirty
            }));
            let log = manager(|m| std::mem::take(&mut m.windows[0].log)).unwrap();
            let all = (log.last().unwrap().1 - from) * 1000.;
            let longest = log.iter().map(|l| l.1 - l.0).fold(0., f64::max) * 1000.;
            println!(
                "{n}: first rows after {:.0} ms, all {most} after {all:.0} ms, longest picture {longest:.1} ms",
                seen * 1000.
            );
            s.step("    of it");
            if n < 2 {
                manager(|m| {
                    m.windows[0].files.show(&small.0, vec![]);
                    m.serve(hwnd)
                });
                settle(300);
                s.step("    gone back")
            }
        }
        // Each a letter, or a click on a column.
        let step = |what: &str, act: &dyn Fn(&mut Files)| {
            manager(|m| m.windows[0].log.clear());
            let from = now();
            manager(|m| {
                let w = &mut m.windows[0];
                w.files.now = from;
                act(&mut w.files);
                w.dirty = true;
                m.serve(hwnd)
            });
            let here = now() - from;
            assert!(until(9000, |m| !m.windows[0].dirty
                && !m.windows[0].log.is_empty()));
            settle(700);
            let done = manager(|m| m.windows[0].log.last().unwrap().1).unwrap();
            println!(
                "{what:<30} {:>7.1} ms for this thread, {:>7.1} ms to the last picture",
                here * 1000.,
                (done - from) * 1000.
            )
        };
        step("the filter opens", &|f| f.act(::files::Deed::Filter));
        for c in "7 x".chars() {
            step(&format!("the letter {c:?}"), &move |f| {
                f.write(&c.to_string())
            })
        }
        step("the filter is empty", &|f| {
            f.key(::files::Key::Escape, Default::default(), false);
        });
        step("choose all", &|f| f.act(::files::Deed::SelectAll));
        step("choose none", &|f| f.act(::files::Deed::SelectNone));
        step("by size", &|f| {
            f.act(::files::Deed::Sort(platform_win::listing::By::Size))
        });
        step("by name", &|f| {
            f.act(::files::Deed::Sort(platform_win::listing::By::Name))
        });
        step("the last file", &|f| {
            f.key(::files::Key::End, Default::default(), false);
        });
        s.step("all that");
        settle(4500);
        manager(|m| m.go_to_rest());
        settle(300);
        s.step("at rest");
        say("a million files");
        leave()
    })
}

/// One thing after another, none beside another as in the real start.
#[test]
#[ignore = "Prints where a start goes. Run by name, in a release build"]
fn the_start() {
    let dir = Scratch::new("weigh");
    (0..40).for_each(|i| drop(dir.file(&format!("a file {i}.txt"))));
    on_stage(|| {
        let mut s = Steps::new();
        let post = Post::new().unwrap();
        s.step("a hidden window");
        let renderer = Rc::new(Renderer::new().unwrap());
        s.step("Direct2D, the fonts and Sable's own marks");
        let card = Card::new(true).unwrap();
        s.step("the processor's own card (WARP)");
        let engine = Engine::new(&renderer, card).unwrap();
        s.step("an engine on it");
        let composer = Composer::new().unwrap();
        s.step("the compositor");
        drop((engine, composer, renderer, post));
        s.step("all of it let go");
        let mut m = Manager::new(None, Post::new().unwrap()).unwrap();
        m.show = SW_SHOWNA;
        m.turns.cards = false;
        m.dress(None);
        s.step("all of it again, as the process does");
        m.ask(Ask::Folder(dir.0.clone())).unwrap();
        MANAGER.set(Some(m));
        s.step("a window, and the question for its folder");
        assert!(until(5000, is_there));
        s.step("the folder, the icons and the first picture");
        settle(200);
        s.step("a moment later");
        say("One window, drawn by the processor");
        let card = Card::new(false).unwrap();
        s.step("the graphics card");
        manager(|m| m.hand_over(card).unwrap());
        s.step("the window on it");
        manager(|m| m.windows[0].dirty = true);
        settle(300);
        s.step("a moment later");
        say("One window, drawn by the card");
        // Without the threads that look for icons.
        settle(4500);
        manager(|m| {
            m.go_to_rest();
            m.hand_over(Card::new(true).unwrap()).unwrap()
        });
        settle(1500);
        s.step("at rest, with the processor again");
        say("One window at rest");
        leave()
    })
}
