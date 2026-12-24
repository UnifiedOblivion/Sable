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

/// The handover, seen from outside. Pictures of the window are taken without
/// a pause while the graphics card takes over. None may be empty, and none
/// may differ from the one before by more than an eye can see.
#[test]
#[ignore = "Needs a graphics card. Run by name"]
fn nobody_sees_the_graphics_card_take_over() {
    on_stage(|| {
        let mut manager = Manager::new().unwrap();
        let hwnd = manager.open().unwrap();
        assert!(manager.engine.warp);
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNA);
        }
        settle(200);
        let before = photograph(hwnd);
        let own = manager.windows[0].screen.picture(&manager.engine).unwrap();
        manager.card = Some(Card::new(false).unwrap());
        let watched = hwnd.0 as isize;
        let (stop, stopped) = mpsc::channel::<()>();
        let seen = std::thread::scope(|s| {
            let eye = s.spawn(move || {
                let mut seen = vec![];
                while stopped.try_recv().is_err() {
                    let at = std::time::Instant::now();
                    seen.push((at, photograph(HWND(watched as _))))
                }
                seen
            });
            std::thread::sleep(Duration::from_millis(100));
            let started = std::time::Instant::now();
            manager.hand_over().unwrap();
            println!("this thread was held for {:?}", started.elapsed());
            settle(150);
            stop.send(()).unwrap();
            eye.join().unwrap()
        });
        assert!(!manager.engine.warp);
        let card = manager.windows[0].screen.picture(&manager.engine).unwrap();
        println!(
            "the processor's and the card's page: {:?}",
            apart(&own, &card)
        );
        let columns: std::collections::BTreeMap<usize, usize> = own
            .pixels
            .as_chunks::<4>()
            .0
            .iter()
            .zip(card.pixels.as_chunks::<4>().0)
            .enumerate()
            .filter(|(_, (a, b))| (0..4).any(|i| a[i].abs_diff(b[i]) > 3))
            .fold(Default::default(), |mut all, (i, _)| {
                *all.entry(i % own.width as usize / 20 * 20).or_default() += 1;
                all
            });
        println!("where they differ, by columns of 20 pixels: {columns:?}");
        println!("{} pictures", seen.len());
        let mut last = &before;
        for (i, (at, now)) in seen.iter().enumerate() {
            let step = apart(last, now);
            if step.0 > 0 {
                println!("picture {i} at {at:?}: {step:?}")
            }
            assert!(step.1 == 0, "picture {i} jumps: {step:?}");
            last = now
        }
        if let Ok(dir) = std::env::var("SABLE_REVIEW") {
            let dir = std::path::Path::new(&dir);
            for (name, image) in [
                ("handover-before.png", &before),
                ("handover-after.png", last),
            ] {
                std::fs::write(dir.join(name), encode_png(image).unwrap()).unwrap()
            }
        }
    })
}
