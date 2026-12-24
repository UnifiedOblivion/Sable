//! From the key to what is in a file. A quarter of a minute:
//!
//! `cargo test --release --locked -p sable --bin sable -- --ignored
//! --nocapture lab_of_the_preview`
use super::{
    pictures::{mib, wallpapers},
    *,
};
use crate::files::guest::tests::start_pictures;
use platform_win::{insides::pages, pictures::sample};

fn key(key: ::files::Key) {
    manager(|m| key_in(m, key));
}
/// As the window does it with one from the keyboard.
fn key_in(m: &mut Manager, key: ::files::Key) {
    let w = &mut m.windows[0];
    let hwnd = w.hwnd;
    w.files.now = now();
    w.files.key(key, Default::default(), false);
    w.files.lay();
    w.dirty = true;
    m.serve(hwnd)
}
/// The milliseconds from a key to the first picture after it, and to the one
/// with what is in the file.
fn press(what: ::files::Key) -> (f64, f64) {
    let drawn = |m: &Manager| m.windows[0].log.last().map_or(0., |l| l.1);
    let from = now();
    key(what);
    let mut first = 0.;
    assert!(until(10_000, |m| {
        let at = drawn(m);
        if first == 0. && at > from {
            first = at - from
        }
        let v = m.windows[0].files.view(true).unwrap();
        v.is_whole() && !m.windows[0].dirty
    }));
    let last = manager(|m| drawn(m)).unwrap();
    (first * 1000., (last - from) * 1000.)
}

#[test]
#[ignore = "Takes a quarter of a minute. Run by name, in a release build"]
fn lab_of_the_preview() {
    use ::files::Key;
    let own = Scratch::new("looks");
    let real = own.0.join("real");
    std::fs::create_dir(&real).unwrap();
    for (i, from) in wallpapers().iter().enumerate() {
        std::fs::copy(from, real.join(format!("{i:02}.jpg"))).unwrap();
    }
    let hz = cycles_a_second();
    let many = own.0.join("a folder of ten thousand");
    std::fs::create_dir(&many).unwrap();
    (0..10_000).for_each(|i| drop(std::fs::File::create(many.join(format!("{i}.txt")))));
    {
        let _apartment = platform_win::Apartment::enter();
        let write = |name: &str, bytes: Vec<u8>| std::fs::write(own.0.join(name), bytes).unwrap();
        let photo = sample::photo((4000, 3000), 6, (160, 120), 3).unwrap();
        write("b photo of 12 megapixels.jpg", photo);
        let code = include_str!("../window.rs").repeat(40);
        write("c code.rs", code.into_bytes());
        write("d paper.pdf", pages::sample(&[(595, 842); 100]));
        write("e nothing known.bin", vec![0, 1, 2, 3])
    }
    on_stage(|| {
        open(&own.0, Preferences::default());
        assert!(until(5000, is_there));
        manager(|m| m.work.looks.join(start_pictures(&name())));
        manager(|m| m.hand_over(Card::new(false).unwrap()).unwrap());
        settle(1000);
        weigh::say("before any preview");
        for i in 0..6 {
            let name = manager(|m| {
                let f = m.windows[0].files.pane().folder.as_ref().unwrap();
                f.list.shown(f.rows[i] as usize).into_owned()
            });
            let name = name.unwrap();
            key(Key::Home);
            (0..i).for_each(|_| key(Key::Down));
            settle(200);
            let once = press(Key::Space);
            settle(400);
            key(Key::Space);
            settle(400);
            let again = press(Key::Space);
            println!(
                "{name}: the sheet after {:.1} ms, what is in it after {:.1} ms; again {:.1} and {:.1}",
                once.0, once.1, again.0, again.1
            );
            settle(300);
            key(Key::Space);
            settle(300)
        }
        go(&real);
        settle(500);
        key(Key::Home);
        press(Key::Space);
        settle(500);
        let n = manager(|m| m.windows[0].log.len()).unwrap();
        let mut times: Vec<f64> = (0..30).map(|_| press(Key::Down).1).collect();
        times.sort_by(f64::total_cmp);
        let logs = manager(|m| m.windows[0].log[n..].to_vec()).unwrap();
        let slowest = logs.iter().map(|l| (l.1 - l.0) * 1000.).fold(0., f64::max);
        println!(
            "through {} wallpapers: {:.0} ms in the middle, {:.0} at most; the longest picture of \
             the window {slowest:.1} ms",
            times.len(),
            times[times.len() / 2],
            times[times.len() - 1]
        );
        println!("with the last of them {:.1} MiB", mib());
        key(Key::Space);
        settle(500);
        // It comes out of its file again and again. Between two of its ways
        // nothing moves, and those times are left out.
        for path in [&real, &own.0] {
            go(path);
            key(Key::Home);
            (0..3).for_each(|_| key(Key::Down));
            let mut last = 0.;
            let (took, mut apart, share, _) = scroll(3., hz, |m, at| {
                if at - last > 0.35 {
                    last = at;
                    key_in(m, Key::Space)
                }
            });
            apart.retain(|t| *t < 60.);
            let slowest = took.iter().copied().fold(0., f64::max);
            let frame = manager(|m| m.windows[0].period).unwrap() * 1000.;
            let late = |n: f64| apart.iter().filter(|t| **t > frame * (n + 0.5)).count();
            println!(
                "the sheet comes and goes: {} pictures {frame:.1} ms apart, {:.2} ms in the \
                 middle and {slowest:.2} at most, {} came late, {} of them by more than one; \
                 {share:.1}% of a core",
                took.len(),
                middle_of(took.clone()),
                late(1.),
                late(2.),
            );
            settle(400);
            if manager(|m| m.windows[0].files.view(true).is_some()) == Some(true) {
                key(Key::Escape);
                settle(300)
            }
        }
        settle(1500);
        println!("closed {:.1} MiB", mib());
        leave()
    })
}
