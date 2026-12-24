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
            let mut prefs = Preferences::default();
            prefs.interface_style = style;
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
                let card = Card::new(false).unwrap();
                manager(|m| {
                    m.card = Some(card);
                    let started = std::time::Instant::now();
                    m.hand_over().unwrap();
                    println!("{style:?}: this thread was held {:?}", started.elapsed());
                });
                settle(150);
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
