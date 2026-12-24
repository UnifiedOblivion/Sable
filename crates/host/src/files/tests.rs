//! The windows themselves, on a desktop that is not shown.
use super::{stage::*, *};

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

#[test]
fn a_window_opens_whole_and_hears_of_changes() {
    on_stage(|| {
        let dir = mixed("opens", 40);
        let hwnd = open(&dir.0, Preferences::default());
        // Nothing is shown before the folder is there.
        assert!(!unsafe { IsWindowVisible(hwnd) }.as_bool());
        assert!(until(5000, is_there));
        assert!(unsafe { IsWindowVisible(hwnd) }.as_bool());
        manager(|m| {
            assert_eq!(names(m).len(), 45);
            // The first picture had every icon.
            let (own, kinds) = m.windows[0].files.missing();
            assert!(own.is_empty() && kinds.is_empty(), "{kinds:?}");
        });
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
    use std::time::Instant;
    on_stage(|| {
        let dir = mixed("late", 12);
        open(&dir.0, Preferences::default());
        assert!(until(5000, is_there));
        let post = manager(|m| m.post.clone()).unwrap();
        let folder = || Ask::Folder(dir.0.clone());
        let after = |ms| Instant::now() + Duration::from_millis(ms);
        let count = || manager(|m| m.windows.len()).unwrap();

        let window = beside(|| post.show(folder(), after(5000))).expect("in time");
        assert!(unsafe { IsWindowVisible(HWND(window as _)) }.as_bool());
        assert_eq!(count(), 2);
        // The windows' thread is busy for longer than anybody waits.
        let told = std::thread::scope(|s| {
            let asks = s.spawn(|| post.show(folder(), after(50)));
            std::thread::sleep(Duration::from_millis(150));
            asks.join().unwrap()
        });
        assert_eq!(told, None);
        settle(400);
        assert_eq!(count(), 2);
        // It is made in time, and the time is up before it can be shown.
        let asked = Asked::new(after(300));
        post.send(News::Ask(folder(), asked.clone()));
        manager(|m| m.take_news());
        let made = manager(|m| m.windows[2].hwnd).unwrap();
        std::thread::sleep(Duration::from_millis(350));
        settle(400);
        assert_eq!(count(), 2);
        assert!(!unsafe { IsWindow(Some(made)) }.as_bool());
        assert_eq!(asked.wait(), None);
        // Setup knows a Sable by the name of its windows' class.
        assert!(unsafe { frame::CLASS.to_string() }
            .unwrap()
            .starts_with("Sable."));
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
                        m.card = Some(card);
                        let started = std::time::Instant::now();
                        m.hand_over().unwrap();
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
