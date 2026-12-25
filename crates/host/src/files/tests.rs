//! The windows themselves, on a desktop that is not shown.
use super::{files::serve::Errand, stage::*, *};

mod below;
mod chosen;
mod groups;
mod pictures;
mod places;
mod preview;
mod rename;

/// How far two pictures are apart: the largest step in any channel, and how
/// many pixels differ by more than what an eye can see.
fn apart(a: &Image, b: &Image) -> (u8, usize) {
    assert_eq!((a.width, a.height), (b.width, b.height));
    let steps = a
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.pixels.as_chunks::<4>().0);
    steps.fold((0, 0), |(most, seen), (a, b)| {
        let step = (0..4).map(|i| a[i].abs_diff(b[i])).max().unwrap();
        (most.max(step), seen + usize::from(step > 3))
    })
}
fn keep(name: &str, image: &Image) {
    if let Ok(dir) = std::env::var("SABLE_REVIEW") {
        std::fs::write(Path::new(&dir).join(name), encode_png(image).unwrap()).unwrap()
    }
}
/// A folder with a bit of everything.
fn mixed(name: &str, n: usize) -> Scratch {
    let dir = Scratch::new(name);
    for i in 0..n {
        let ending = ["txt", "png", "docx", "zip", "rs", "mp3"][i % 6];
        dir.file(&format!("A file with a name {i}.{ending}"));
        if i % 9 == 0 {
            std::fs::create_dir(dir.0.join(format!("Folder {i}"))).unwrap()
        }
    }
    dir
}
fn names(m: &Manager) -> Vec<String> {
    let f = m.windows[0].files.pane().folder.as_ref().unwrap();
    let name = |i: &u32| f.list.shown(*i as usize).into_owned();
    f.rows.iter().map(name).collect()
}
fn press(hwnd: HWND, key: VIRTUAL_KEY) {
    unsafe {
        for msg in [WM_KEYDOWN, WM_KEYUP] {
            PostMessageW(Some(hwnd), msg, WPARAM(key.0 as usize), LPARAM(1)).unwrap()
        }
    }
}

/// Text as large as Windows makes it: all of the window grows with it, and
/// it stays on the display.
#[test]
fn a_window_is_as_large_as_windows_makes_its_text() {
    on_stage(|| {
        let dir = mixed("large", 4);
        frame::set_text_size(2.25);
        let hwnd = open(&dir.0, Preferences::default());
        assert!(until(5000, is_there));
        let dpi = frame::scale(hwnd) / 2.25;
        let of = |m: &mut Manager| {
            let f = &m.windows[0].files;
            (f.scale, f.size, f.layout.panes[0].rows.len())
        };
        let (large, room, rows) = manager(of).unwrap();
        assert_eq!(large, dpi * 2.25);
        assert!(rows > 0, "{room:?}");
        let mut least = MINMAXINFO::default();
        let at = LPARAM(&raw mut least as isize);
        unsafe { SendMessageW(hwnd, WM_GETMINMAXINFO, None, Some(at)) };
        let screen = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        let least = least.ptMinTrackSize;
        assert!(least.x <= screen.0 && least.y <= screen.1, "{least:?}");
        // Somebody sets it back while the window is open.
        frame::set_text_size(1.);
        frame::tell(hwnd, frame::Event::Look);
        assert!(until(2000, |m| of(m).0 == dpi));
        let (_, now, _) = manager(of).unwrap();
        assert!((now.0 - room.0 * 2.25).abs() < 1.5, "{now:?}");
        leave()
    })
}
#[test]
fn a_window_opens_whole_and_hears_of_changes() {
    on_stage(|| {
        let dir = mixed("opens", 40);
        let from = now();
        let hwnd = open(&dir.0, Preferences::default());
        // Nothing is shown before the folder is there.
        assert!(!unsafe { IsWindowVisible(hwnd) }.as_bool());
        assert!(until(5000, is_there));
        let took = now() - from;
        assert!(unsafe { IsWindowVisible(hwnd) }.as_bool());
        assert_eq!(manager(|m| names(m).len()), Some(45));
        let whole = |m: &mut Manager| {
            let (own, kinds) = m.windows[0].files.missing();
            own.is_empty() && kinds.is_empty()
        };
        // The first picture had every icon. On a PC at full load they may
        // need longer than the folder waits for them, and come after it.
        let waited = took >= work::ICONS.as_secs_f64();
        assert!(manager(whole) == Some(true) || waited, "{took}");
        assert!(until(5000, whole));
        // The watch is on. A file comes, and one goes.
        let heard = |m: &mut Manager| m.watched.iter().any(Watched::is_on);
        assert!(until(5000, heard));
        let new = dir.file("0 the newest.txt");
        assert!(until(5000, |m| names(m).contains(&"0 the newest.txt".into())));
        std::fs::remove_file(new).unwrap();
        assert!(until(5000, |m| names(m).len() == 45));
        // Keys go to the list.
        press(hwnd, VK_END);
        let last = |m: &mut Manager| {
            let f = m.windows[0].files.pane().folder.as_ref().unwrap();
            f.cursor_row() == Some(44) && f.chosen.count() == 1
        };
        assert!(until(2000, last));
        press(hwnd, VK_HOME);
        press(hwnd, VK_RETURN);
        let inside = dir.0.join("Folder 0");
        assert!(until(5000, |m| m.windows[0].files.pane().path == inside));
        unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap() };
        assert!(until(2000, |m| m.windows.is_empty() && m.empty.is_some()));
        assert!(manager(|m| m.watched.is_empty()).unwrap());
        leave()
    })
}

/// Whoever asks from outside opens the folder elsewhere when it takes too
/// long. Then no window may come after all.
#[test]
fn a_window_that_comes_too_late_is_never_seen() {
    on_stage(|| {
        let dir = mixed("late", 12);
        for name in ["one", "two", "three"] {
            std::fs::create_dir(dir.0.join(name)).unwrap()
        }
        open(&dir.0, Preferences::default());
        assert!(until(5000, is_there));
        let post = manager(|m| m.post.clone()).unwrap();
        let folder = |name: &str| Ask::Folder(dir.0.join(name));
        let after = |ms| Errand::within(Duration::from_millis(ms));
        let count = || manager(|m| m.windows.len()).unwrap();

        let window = beside(|| post.show(folder("one"), after(5000))).expect("in time");
        assert!(unsafe { IsWindowVisible(HWND(window as _)) }.as_bool());
        assert_eq!(count(), 2);
        // The windows' thread is busy for longer than anybody waits.
        let told = std::thread::scope(|s| {
            let asks = s.spawn(|| post.show(folder("two"), after(50)));
            std::thread::sleep(Duration::from_millis(150));
            asks.join().unwrap()
        });
        assert_eq!(told, None);
        settle(400);
        assert_eq!(count(), 2);
        // It is made in time, and the time is up before it can be shown.
        let asked = Asked::new(after(300));
        post.send(News::Ask(folder("three"), asked.clone()));
        manager(|m| m.take_news());
        let made = manager(|m| m.windows[2].hwnd).unwrap();
        std::thread::sleep(Duration::from_millis(350));
        settle(400);
        assert_eq!(count(), 2);
        assert!(!unsafe { IsWindow(Some(made)) }.as_bool());
        assert_eq!(asked.wait(), None);
        // With hardly any time left the window comes before its folder does.
        let slow = Path::new(r"\\192.0.2.1\nobody");
        // A PC at full load may need more than that for a window at all.
        let mut times = [120, 500, 2000].into_iter();
        let told = times.find_map(|ms| beside(|| post.show(Ask::Folder(slow.into()), after(ms))));
        let made = HWND(told.expect("without its folder") as _);
        assert_eq!(count(), 3);
        manager(|m| {
            let i = m.at(made).unwrap();
            assert!(m.windows[i].files.pane().folder.is_none());
        });
        // Two wait for one window, and one of them has gone when it comes.
        let (gone, waits) = (Asked::new(after(150)), Asked::new(after(5000)));
        for asked in [&gone, &waits] {
            post.send(News::Ask(folder("two"), asked.clone()))
        }
        manager(|m| {
            m.take_news();
            assert_eq!((m.windows.len(), m.windows[3].asked.len()), (4, 2))
        });
        std::thread::sleep(Duration::from_millis(200));
        settle(400);
        let shown = beside(|| waits.wait()).expect("somebody waited");
        assert_eq!((gone.wait(), count()), (None, 4));
        assert!(unsafe { IsWindowVisible(HWND(shown as _)) }.as_bool());
        // One that nobody has heard of goes again, and one that somebody
        // uses stays.
        let unheard = |hwnd: HWND, errand: Errand| unsafe {
            let number = WPARAM(errand.number as usize);
            let message = super::files::serve::unheard();
            PostMessageW(Some(hwnd), message, number, LPARAM(0)).unwrap();
            settle(50);
            IsWindow(Some(hwnd)).as_bool()
        };
        for used in [false, true] {
            let errand = after(5000);
            let home = beside(|| post.show(Ask::Home, errand)).unwrap();
            let home = HWND(home as _);
            assert!(unheard(home, after(0)), "it was for another errand");
            if used {
                press(home, VK_DOWN)
            }
            assert_eq!(unheard(home, errand), used);
        }
        // Setup knows a Sable by the name of its windows' class.
        assert!(unsafe { frame::CLASS.to_string() }
            .unwrap()
            .starts_with("Sable."));
        leave()
    })
}

/// Longer than this the windows' thread waits for somebody. At full load it
/// may get no processor for some tenths of a second, and that is no wait.
const WAITS: f64 = 1000.;
/// Let the windows live until something is so, and say what the longest time
/// was in which they did nothing else, in milliseconds.
fn held(ms: u64, mut is: impl FnMut(&mut Manager) -> bool) -> (bool, f64) {
    let (mut last, mut most) = (now(), 0f64);
    let done = until(ms, |m| {
        let at = now();
        // The clock that looks in comes some fifteen milliseconds apart.
        (last, most) = (at, most.max(at - last));
        is(m)
    });
    (done, most * 1000.)
}
/// A network drive whose server is gone takes half a minute to say so. No
/// other folder waits for it, nor does anything a person does.
#[test]
fn a_server_that_is_gone_keeps_nobody_waiting() {
    on_stage(|| {
        let (dir, other) = (mixed("server", 30), mixed("beside", 30));
        let hwnd = open(&dir.0, Preferences::default());
        assert!(until(5000, is_there));
        // Windows remembers for a while that nobody answered there, so every
        // run asks another of these addresses, which nobody has.
        let gone = format!(r"\\192.0.2.{}\nobody", std::process::id() / 4 % 250 + 2);
        manager(|m| {
            m.windows[0].files.now = now();
            m.windows[0].files.show(Path::new(&gone), vec![]);
            m.serve(hwnd)
        });
        let state = |m: &mut Manager| m.windows[0].files.state(0).map(|s| s.title);
        let (says, held_up) = held(2000, |m| {
            m.windows[0].files.now = now();
            state(m).is_some()
        });
        assert!(says && held_up < WAITS, "{held_up} ms");
        // Another window, and what somebody types into the path box: a
        // letter that no server answers for, again and again.
        manager(|m| m.ask(Ask::Folder(other.0.clone())).unwrap());
        let from = now();
        let (opens, held_up) = held(5000, |m| {
            let w = &m.windows[1];
            w.waits.is_none() && w.files.pane().folder.is_some()
        });
        println!("beside it: {:.1} ms", (now() - from) * 1000.);
        assert!(opens && held_up < WAITS, "{held_up} ms");
        manager(|m| {
            m.windows[0].files.act(::files::Deed::EditPath);
            for c in format!(r"{gone}\some folder\x").chars() {
                m.windows[0].files.now = now();
                m.windows[0].files.write(&c.to_string());
                m.windows[0].dirty = true;
                m.serve(hwnd)
            }
        });
        let (_, held_up) = held(400, |_| false);
        assert!(held_up < WAITS, "{held_up} ms");
        // Escape leaves the box, and once more leaves the server alone.
        press(hwnd, VK_ESCAPE);
        press(hwnd, VK_ESCAPE);
        let back = until(2000, |m| {
            let p = m.windows[0].files.pane();
            p.going.is_none() && p.path == dir.0
        });
        manager(|m| {
            let f = &m.windows[0].files;
            let p = f.pane();
            let where_to = p.going.as_ref().map(|g| (&g.path, now() - g.since));
            assert!(
                back,
                "at {:?}, on the way to {where_to:?}, {:?}, {:?}, writes {}",
                p.path,
                p.trouble,
                f.part,
                f.writes()
            )
        });
        assert!(manager(|m| names(m).len()).unwrap() > 30);
        let from = now();
        leave();
        assert!(now() - from < 1.)
    })
}

/// A folder in which files come and go all the time, as in one that a
/// program builds in. It is read again a few times a second and not more
/// often, the rows stay under the eye, and in the end all is as it is.
#[test]
fn a_folder_that_changes_all_the_time_stays_calm() {
    on_stage(|| {
        let dir = mixed("busy", 200);
        open(&dir.0, Preferences::default());
        assert!(until(5000, is_there));
        assert!(until(5000, |m| m.watched.iter().any(Watched::is_on)));
        let stop = std::sync::atomic::AtomicBool::new(false);
        let done = || stop.load(std::sync::atomic::Ordering::Relaxed);
        // Somebody has scrolled down and chosen a file.
        manager(|m| {
            let f = m.windows[0].files.pane_mut().folder.as_mut().unwrap();
            f.only(f.rows[100]);
            f.top = 28. * 95.
        });
        let place = |m: &mut Manager| {
            let f = m.windows[0].files.pane().folder.as_ref().unwrap();
            let row = f.cursor_row().unwrap();
            let name = f.list.shown(f.rows[row] as usize).into_owned();
            (name, row as f64 * 28. - f.top)
        };
        let before = manager(place).unwrap();
        let (mut reads, mut last) = (0, 0.);
        std::thread::scope(|s| {
            let busy = s.spawn(|| {
                let mut n = 0;
                while !done() {
                    // Above what is in sight, and below it.
                    for front in ["0", "z"] {
                        dir.file(&format!("{front} busy {n}.tmp"));
                        if n >= 20 {
                            let old = dir.0.join(format!("{front} busy {}.tmp", n - 20));
                            std::fs::remove_file(old).unwrap()
                        }
                    }
                    n += 1
                }
                n
            });
            let (_, held_up) = held(2500, |m| {
                let read = m.watched[0].read_at();
                reads += usize::from(read != last);
                last = read;
                assert_eq!(place(m), before, "the rows moved");
                false
            });
            stop.store(true, std::sync::atomic::Ordering::Relaxed);
            let n = busy.join().unwrap();
            println!("{n} times two files, {reads} / 2 reads, held up for {held_up:.1} ms");
            assert!(n > 40 && held_up < WAITS)
        });
        // Each is written down when it begins and when it is done.
        assert!((4..=10).contains(&(reads / 2)), "read {reads} / 2 times");
        let all = std::fs::read_dir(&dir.0).unwrap().count();
        assert!(until(3000, |m| names(m).len() == all));
        settle(400);
        let after = manager(|m| (names(m).len(), place(m))).unwrap();
        assert_eq!(after, (all, before));
        leave()
    })
}

/// A folder that is open is not opened twice, and files in it are chosen
/// where it is. Home is opened as often as somebody wants it.
#[test]
fn a_folder_that_is_open_comes_to_the_front() {
    on_stage(|| {
        let dir = mixed("again", 60);
        let first = open(&dir.0, Preferences::default());
        assert!(until(5000, is_there));
        let post = manager(|m| m.post.clone()).unwrap();
        let ask = |ask: Ask| {
            let errand = Errand::within(Duration::from_secs(5));
            beside(|| post.show(ask, errand)).map(|w| HWND(w as _))
        };
        let title = |hwnd| unsafe {
            let mut text = [0; 200];
            let n = GetWindowTextW(hwnd, &mut text) as usize;
            String::from_utf16_lossy(&text[..n])
        };
        let own = dir.0.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(title(first), own);
        unsafe {
            let _ = ShowWindow(first, SW_SHOWMINNOACTIVE);
        }
        assert_eq!(ask(Ask::Folder(dir.0.clone())), Some(first));
        let select = |name: &str| Ask::Select {
            folder: dir.0.clone(),
            names: vec![name.into()],
        };
        assert_eq!(ask(select("A file with a name 57.zip")), Some(first));
        let chosen = |m: &mut Manager, name: &str| {
            let f = m.windows[0].files.pane().folder.as_ref().unwrap();
            let row = f.cursor_row().unwrap_or(0);
            f.chosen.count() == 1 && f.list.shown(f.rows[row] as usize) == name
        };
        assert!(until(2000, |m| chosen(m, "A file with a name 57.zip")));
        // It was made just now, and the watch may not have said so yet.
        dir.file("made just now.txt");
        assert_eq!(ask(select("made just now.txt")), Some(first));
        assert!(until(5000, |m| chosen(m, "made just now.txt")));
        // In another folder of the same window it has to be read first.
        let inside = dir.0.join("Folder 0");
        let other = ask(Ask::Folder(inside.clone())).unwrap();
        assert_ne!(other, first);
        assert_eq!(title(other), "Folder 0");
        let homes = [ask(Ask::Home).unwrap(), ask(Ask::Home).unwrap()];
        assert_ne!(homes[0], homes[1]);
        assert_eq!(manager(|m| m.windows.len()), Some(4));
        leave()
    })
}

/// The process stays for a minute after its last window, and for as long as
/// a Sable keeps it.
#[test]
fn the_process_ends_once_nobody_wants_it() {
    use super::files::ready::Ready;
    on_stage(|| {
        let dir = mixed("ends", 3);
        let hwnd = open(&dir.0, Preferences::default());
        assert!(until(5000, is_there));
        manager(|m| m.serving = m.post.serve());
        let goes_on = |rests: f64| {
            manager(|m| {
                m.empty = m.empty.map(|_| now() - rests);
                m.late()
            })
        };
        assert_eq!(goes_on(LINGER * 9.), Some(true), "it has a window");
        // A Sable takes folders over while the window is open.
        let ready = Ready::new().unwrap();
        let from = Instant::now();
        while Keeper::found().is_none() {
            assert!(from.elapsed() < Duration::from_secs(1));
            std::thread::yield_now()
        }
        unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap() };
        assert!(until(2000, |m| m.empty.is_some()));
        assert_eq!(goes_on(LINGER * 9.), Some(true), "it is kept");
        let asleep = |m: &mut Manager| m.plan().1.is_none();
        assert!(until(2000, asleep), "nothing wakes it");
        // That Sable ends, or gives the folders back.
        drop(ready);
        assert!(until(2000, |m| m.keeper.is_none()));
        assert_eq!(goes_on(LINGER / 2.), Some(true));
        assert_eq!(manager(|m| m.serving.is_some()), Some(true));
        assert_eq!(goes_on(LINGER + 1.), Some(false));
        assert_eq!(manager(|m| m.serving.is_some()), Some(false));
        leave()
    })
}

/// UI Automation itself, as Narrator uses it, on a folder longer than a
/// window. Run it by hand:
/// `cargo test -p sable a_screen_reader -- --ignored`
#[test]
#[ignore = "needs a desktop session"]
fn a_screen_reader_reads_a_long_folder() {
    use windows::{core::BSTR, Win32::System::Variant::VARIANT, Win32::UI::Accessibility::*};
    let dir = Scratch::new("reader");
    (0..3000).for_each(|i| drop(dir.file(&format!("file {i}.txt"))));
    on_stage(|| {
        let hwnd = open(&dir.0, Preferences::default()).0 as isize;
        assert!(until(5000, is_there));
        beside(|| unsafe {
            let uia: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
            let window = uia.ElementFromHandle(HWND(hwnd as _)).unwrap();
            assert_eq!(
                window.CurrentControlType().unwrap(),
                UIA_WindowControlTypeId
            );
            let by_type = |kind: UIA_CONTROLTYPE_ID| {
                uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(kind.0))
                    .unwrap()
            };
            let list = window
                .FindFirst(TreeScope_Descendants, &by_type(UIA_ListControlTypeId))
                .unwrap();
            assert!(list
                .CurrentName()
                .unwrap()
                .to_string()
                .starts_with("Files in"));
            // The rows in sight are there at once, and no others.
            let rows = list
                .FindAll(TreeScope_Children, &by_type(UIA_ListItemControlTypeId))
                .unwrap();
            let seen = rows.Length().unwrap();
            assert!((10..60).contains(&seen), "{seen} rows");
            let place = |e: &IUIAutomationElement| {
                let ask = |what| e.GetCurrentPropertyValue(what).unwrap();
                (
                    i32::try_from(&ask(UIA_PositionInSetPropertyId)).unwrap(),
                    i32::try_from(&ask(UIA_SizeOfSetPropertyId)).unwrap(),
                )
            };
            let first = rows.GetElement(0).unwrap();
            assert_eq!(first.CurrentName().unwrap(), BSTR::from("file 0.txt"));
            assert_eq!(place(&first), (1, 3000));
            assert!(first
                .CurrentHelpText()
                .unwrap()
                .to_string()
                .contains("Today"));
            // One far below is found by its name, and read where it is.
            let all: IUIAutomationItemContainerPattern = list
                .GetCurrentPatternAs(UIA_ItemContainerPatternId)
                .unwrap();
            let name = VARIANT::from("file 2500.txt");
            let far = all
                .FindItemByProperty(None, UIA_NamePropertyId, &name)
                .unwrap();
            assert_eq!(place(&far), (2501, 3000));
            assert!(far.CurrentIsOffscreen().unwrap().as_bool());
            let next = all
                .FindItemByProperty(&far, UIA_PROPERTY_ID(0), &VARIANT::default())
                .unwrap();
            assert_eq!(next.CurrentName().unwrap(), BSTR::from("file 2501.txt"));
            // Asked into sight, it is a row like the others.
            let real: IUIAutomationVirtualizedItemPattern = far
                .GetCurrentPatternAs(UIA_VirtualizedItemPatternId)
                .unwrap();
            real.Realize().unwrap();
            let wait = |what: &str, is: &dyn Fn() -> bool| {
                let from = std::time::Instant::now();
                while !is() {
                    assert!(from.elapsed() < Duration::from_secs(3), "{what}");
                    std::thread::sleep(Duration::from_millis(20))
                }
            };
            wait("it came into sight", &|| {
                !far.CurrentIsOffscreen().unwrap().as_bool()
            });
            // Choose it, and another beside it.
            for (row, add) in [(&far, false), (&next, true)] {
                let item: IUIAutomationSelectionItemPattern =
                    row.GetCurrentPatternAs(UIA_SelectionItemPatternId).unwrap();
                if add {
                    item.AddToSelection().unwrap()
                } else {
                    item.Select().unwrap()
                }
                wait("it was chosen", &|| {
                    item.CurrentIsSelected().unwrap().as_bool()
                });
            }
            let chosen: IUIAutomationSelectionPattern =
                list.GetCurrentPatternAs(UIA_SelectionPatternId).unwrap();
            assert!(chosen.CurrentCanSelectMultiple().unwrap().as_bool());
            assert_eq!(chosen.GetCurrentSelection().unwrap().Length().unwrap(), 2);
            // A name typed into the filter by voice.
            let edits = window
                .FindAll(TreeScope_Descendants, &by_type(UIA_EditControlTypeId))
                .unwrap();
            let filter = (0..edits.Length().unwrap())
                .map(|i| edits.GetElement(i).unwrap())
                .find(|e| e.CurrentName().unwrap() == *words::FILTER)
                .unwrap();
            let text: IUIAutomationValuePattern =
                filter.GetCurrentPatternAs(UIA_ValuePatternId).unwrap();
            text.SetValue(&BSTR::from("file 2999.txt")).unwrap();
            wait("the filter left one file", &|| {
                let rows = list
                    .FindAll(TreeScope_Children, &by_type(UIA_ListItemControlTypeId))
                    .unwrap();
                rows.Length().unwrap() == 1
            });
        });
        leave()
    })
}

/// The same folder as icons: a grid, whose lines and columns a reader is told.
#[test]
#[ignore = "needs a desktop session"]
fn a_screen_reader_reads_a_grid_of_icons() {
    use windows::{core::BSTR, Win32::System::Variant::VARIANT, Win32::UI::Accessibility::*};
    let dir = Scratch::new("grid");
    (1000..1503).for_each(|i| drop(dir.file(&format!("file {i}.txt"))));
    on_stage(|| {
        let hwnd = open(&dir.0, Preferences::default()).0 as isize;
        assert!(until(5000, is_there));
        manager(|m| {
            let w = &mut m.windows[0];
            w.files.act(::files::Deed::Look(::files::Shape::Icons(96)));
            m.serve(HWND(hwnd as _))
        });
        settle(100);
        let across = manager(|m| m.windows[0].files.grid(0).across as i32).unwrap();
        beside(|| unsafe {
            let uia: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
            let window = uia.ElementFromHandle(HWND(hwnd as _)).unwrap();
            let kind = VARIANT::from(UIA_ListControlTypeId.0);
            let is_list = uia
                .CreatePropertyCondition(UIA_ControlTypePropertyId, &kind)
                .unwrap();
            let list = window.FindFirst(TreeScope_Descendants, &is_list).unwrap();
            let grid: IUIAutomationGridPattern =
                list.GetCurrentPatternAs(UIA_GridPatternId).unwrap();
            let lines = 503_u32.div_ceil(across as u32) as i32;
            assert_eq!(grid.CurrentColumnCount().unwrap(), across);
            assert_eq!(grid.CurrentRowCount().unwrap(), lines);
            // One in sight, and one far below that has no place yet.
            for (line, column) in [(1, 2), (lines - 2, 1)] {
                let one = grid.GetItem(line, column).unwrap();
                let name = format!("file {}.txt", 1000 + line * across + column);
                assert_eq!(one.CurrentName().unwrap(), BSTR::from(name));
                let place: IUIAutomationGridItemPattern =
                    one.GetCurrentPatternAs(UIA_GridItemPatternId).unwrap();
                let at = (
                    place.CurrentRow().unwrap(),
                    place.CurrentColumn().unwrap(),
                    place.CurrentRowSpan().unwrap(),
                );
                assert_eq!(at, (line, column, 1));
                let of = place.CurrentContainingGrid().unwrap();
                assert!(uia.CompareElements(&of, &list).unwrap().as_bool());
                // What the list shows beside a name is said here as well.
                assert!(one.CurrentHelpText().unwrap().to_string().contains("Today"))
            }
            assert!(grid.GetItem(lines, 0).is_err() && grid.GetItem(0, across).is_err())
        });
        leave()
    })
}

/// The sheets that stay between two pictures are those that would be drawn:
/// after a while, after the window got another size, and after it got a list.
fn the_sheets_that_stay(warp: bool) {
    let dir = mixed("sheets", 40);
    for (style, material) in [
        (InterfaceStyle::Sable, Material::LiquidGlass),
        (InterfaceStyle::Sable, Material::Graphite),
        (InterfaceStyle::Dither, Material::PureObsidian),
        (InterfaceStyle::Focus, Material::PureObsidian),
    ] {
        let prefs = Preferences {
            interface_style: style,
            material,
            ..Default::default()
        };
        let hwnd = open(&dir.0, prefs);
        assert!(until(5000, is_there));
        if !warp {
            manager(|m| m.hand_over(Card::new(false).unwrap()).unwrap());
        }
        for (w, h) in [(1180, 760), (1043, 699), (1180, 760)] {
            unsafe {
                let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
                SetWindowPos(hwnd, None, 0, 0, w, h, flags).unwrap()
            }
            settle(60);
            let picture = |fresh: bool| {
                manager(|m| {
                    for _ in 0..3 {
                        if fresh {
                            m.windows[0].screen.trim()
                        }
                        m.draw(0).unwrap()
                    }
                    m.windows[0].screen.picture(&m.engine).unwrap()
                })
                .unwrap()
            };
            let (kept, fresh) = (picture(false), picture(true));
            assert_eq!((kept.width, kept.height), frame::size(hwnd));
            assert_eq!(apart(&kept, &fresh), (0, 0), "{style:?}, {material:?}");
            assert!(kept.pixels.iter().any(|p| *p != 0))
        }
        leave()
    }
}
#[test]
fn the_sheets_that_stay_are_those_that_would_be_drawn() {
    on_stage(|| the_sheets_that_stay(true))
}
#[test]
#[ignore = "Needs a graphics card. Run by name"]
fn the_sheets_that_stay_on_the_card_are_those_that_would_be_drawn() {
    on_stage(|| the_sheets_that_stay(false))
}

/// The handover, seen from outside. Pictures of the window are taken without
/// a pause while the graphics card takes over. None may be empty, and none
/// may differ from the one before by more than an eye can see.
#[test]
#[ignore = "Needs a graphics card. Run by name"]
fn nobody_sees_the_graphics_card_take_over() {
    on_stage(|| {
        let dir = mixed("handover", 60);
        let mut bad = false;
        for style in [
            InterfaceStyle::Sable,
            InterfaceStyle::Dither,
            InterfaceStyle::Focus,
        ] {
            let prefs = Preferences {
                interface_style: style,
                ..Default::default()
            };
            let hwnd = open(&dir.0, prefs);
            assert!(until(5000, is_there));
            settle(300);
            let own = manager(|m| {
                assert!(m.engine.warp);
                // The pointer and a choice are in the picture too.
                m.windows[0].screen.picture(&m.engine).unwrap()
            })
            .unwrap();
            let before = photograph(hwnd);
            let watched = hwnd.0 as isize;
            let (stop, stopped) = mpsc::channel::<()>();
            let seen = std::thread::scope(|s| {
                let eye = s.spawn(move || {
                    let mut seen = vec![];
                    while stopped.try_recv().is_err() {
                        seen.push(photograph(HWND(watched as _)))
                    }
                    seen
                });
                settle(100);
                // To the card, back to the processor at rest, and once more.
                for warp in [false, true, false] {
                    let card = Card::new(warp).unwrap();
                    manager(|m| {
                        let started = std::time::Instant::now();
                        m.hand_over(card).unwrap();
                        println!("{style:?}: this thread was held {:?}", started.elapsed());
                    });
                    settle(150)
                }
                stop.send(()).unwrap();
                // The last picture may still need an answer from the window.
                while !eye.is_finished() {
                    settle(5)
                }
                eye.join().unwrap()
            });
            let card = manager(|m| {
                assert!(!m.engine.warp);
                m.windows[0].screen.picture(&m.engine).unwrap()
            })
            .unwrap();
            let pages = apart(&own, &card);
            println!("{style:?}: {} pictures, pages {pages:?}", seen.len());
            keep(&format!("handover-{style:?}-before.png"), &own);
            keep(&format!("handover-{style:?}-after.png"), &card);
            let mut last = &before;
            for (i, now) in seen.iter().enumerate() {
                let step = apart(last, now);
                if step != (0, 0) {
                    println!("{style:?}: picture {i} is {step:?} from the last")
                }
                // The two draw a round corner alike but for a shade. One
                // pixel of it, a step of a twentieth, is less than an eye
                // finds in a window even when it is told where to look.
                bad |= step.0 > 13 || step.1 > 12;
                last = now
            }
            leave()
        }
        assert!(!bad, "a picture jumps")
    })
}
/// The real window as the compositor has it, for whoever wants to look.
#[test]
#[ignore = "Writes pictures to the folder in SABLE_REVIEW"]
fn look_at_the_real_window() {
    on_stage(|| {
        let dir = mixed("real", 60);
        for (name, style, material) in [
            ("sable", InterfaceStyle::Sable, Material::LiquidGlass),
            ("light", InterfaceStyle::Sable, Material::LightLiquidGlass),
            ("dither", InterfaceStyle::Dither, Material::PureObsidian),
            ("focus", InterfaceStyle::Focus, Material::PureObsidian),
        ] {
            let prefs = Preferences {
                interface_style: style,
                material,
                ..Default::default()
            };
            let hwnd = open(&dir.0, prefs);
            assert!(until(5000, is_there));
            settle(400);
            let glass = manager(|m| m.windows[0].glass.is_some());
            println!("{name}: glass {glass:?}");
            keep(&format!("real-{name}.png"), &photograph(hwnd));
            leave()
        }
    })
}
