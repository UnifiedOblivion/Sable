//! Ten thousand pictures in a window: how soon the first are there, and what
//! it takes to go through them. Half a minute:
//!
//! `cargo test --release --locked -p sable --bin sable -- --ignored
//! --nocapture lab_of_ten_thousand_pictures`
use super::*;
use ::files::{Deed, Shape};
use platform_win::pictures::sample;

/// Files with these names, all of them one of a few on the disk.
fn links(dir: &Path, of: &[PathBuf], n: usize) {
    for i in 0..n {
        let from = &of[i % of.len()];
        let ending = from.extension().unwrap().to_string_lossy();
        std::fs::hard_link(from, dir.join(format!("IMG_{i:05}.{ending}"))).unwrap()
    }
}
/// Real pictures of some size: those Windows brings for the desktop.
pub fn wallpapers() -> Vec<PathBuf> {
    let mut folders = vec![PathBuf::from(r"C:\Windows\Web")];
    let mut all = vec![];
    while let Some(folder) = folders.pop() {
        for file in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = file.path();
            if path.is_dir() {
                folders.push(path)
            } else if path.extension().is_some_and(|e| e == "jpg" || e == "png") {
                all.push(path)
            }
        }
    }
    all.sort();
    all
}
fn look(shape: Shape) {
    manager(|m| {
        let hwnd = m.windows[0].hwnd;
        m.windows[0].files.now = now();
        m.windows[0].files.act(Deed::Look(shape));
        m.windows[0].dirty = true;
        m.serve(hwnd)
    });
}
/// Of the files in sight, how many have a picture and how many are known to
/// have none.
fn seen(m: &Manager) -> (usize, usize, usize) {
    let f = &m.windows[0].files;
    let rows = f.layout.panes[0].rows.clone();
    let folder = f.pane().folder.as_ref().unwrap();
    let known = rows.clone().filter_map(|r| folder.entry(r));
    let known: Vec<bool> = known
        .filter_map(|e| folder.pictures.get(&e))
        .map(|p| p.image.is_some())
        .collect();
    let with = known.iter().filter(|k| **k).count();
    (with, known.len() - with, rows.len())
}
/// Show a folder, and wait for its pictures. The milliseconds to the first
/// of them, to the last, and how many there are.
fn first(path: &Path) -> (f64, f64, usize) {
    let from = now();
    go(path);
    let (mut some, mut all) = (0., 0);
    assert!(until(20_000, |m| {
        let (with, without, rows) = seen(m);
        if with > 0 && some == 0. {
            some = now() - from
        }
        all = with;
        with + without == rows && !m.windows[0].dirty
    }));
    (some * 1000., (now() - from) * 1000., all)
}
pub fn mib() -> f64 {
    Stats::read().unwrap().private_mib
}

#[test]
#[ignore = "Takes half a minute. Run by name, in a release build"]
fn lab_of_ten_thousand_pictures() {
    let hz = cycles_a_second();
    let own = Scratch::new("own");
    let (kinds, many, small) = (own.0.join("kinds"), own.0.join("many"), own.0.join("small"));
    for dir in [&kinds, &many, &small] {
        std::fs::create_dir(dir).unwrap()
    }
    let real: Vec<PathBuf> = wallpapers()
        .iter()
        .enumerate()
        .map(|(i, from)| {
            let ending = from.extension().unwrap().to_string_lossy();
            let to = kinds.join(format!("{i}.{ending}"));
            std::fs::copy(from, &to).unwrap();
            to
        })
        .collect();
    let size = |of: &[PathBuf]| -> u64 { of.iter().map(|p| p.metadata().unwrap().len()).sum() };
    println!("{} pictures, {} MB", real.len(), size(&real) >> 20);
    // As a camera has them, each with a small one inside.
    let photos: Vec<PathBuf> = {
        let _apartment = platform_win::Apartment::enter();
        (0..12)
            .map(|i| {
                let to = kinds.join(format!("photo {i}.jpg"));
                let turn = if i % 4 == 3 { 6 } else { 1 };
                let photo = sample::photo((4000, 3000), turn, (160, 120), i).unwrap();
                std::fs::write(&to, photo).unwrap();
                to
            })
            .collect()
    };
    links(&many, &real, 10_000);
    links(&small, &photos, 10_000);
    let folders = [("wallpapers", &many), ("photos", &small)];
    on_stage(|| {
        let empty = Scratch::new("empty");
        open(&own.0, Preferences::default());
        assert!(until(5000, is_there));
        manager(|m| m.hand_over(Card::new(false).unwrap()).unwrap());
        // The folders in it are looked at in the same way.
        look(Shape::Icons(96));
        settle(1500);
        weigh::say("before any picture");
        for (name, path) in folders {
            let (some, all, n) = first(path);
            println!("{name}: the first after {some:.0} ms, all {n} in sight after {all:.0} ms");
            settle(300);
            go(&empty.0);
            let (some, all, n) = first(path);
            println!("  again, from memory: {some:.0} and {all:.0} ms, {n}");
        }
        for (name, path) in folders {
            go(path);
            let mut t = Table::default();
            type Act = fn(&mut Manager, f64);
            let ways: [(&str, Act); 2] = [
                ("slowly", |m, _| wheel(m, 0.06)),
                ("fast", |m, _| wheel(m, 0.6)),
            ];
            for (how, act) in ways {
                let (mut bare, mut looks, mut most) = (0, 0, 0f64);
                let (mut drawn, mut weighed) = (0, 0.);
                let own = || {
                    let mut n = 0;
                    unsafe { QueryThreadCycleTime(GetCurrentThread(), &mut n) };
                    n
                };
                let (from, before) = (now(), own());
                let r = scroll(3., hz, |m, at| {
                    act(m, at);
                    let n = m.windows[0].log.len();
                    if n != drawn {
                        drawn = n;
                        let (with, without, rows) = seen(m);
                        bare += rows - with - without;
                        looks += rows
                    }
                    // To read this takes longer than to draw.
                    if at - weighed > 0.5 {
                        weighed = at;
                        most = most.max(mib())
                    }
                });
                let share = (own() - before) as f64 / hz / (now() - from) * 100.;
                report_scroll(&mut t, &format!("{name}, {how}"), r);
                let end = now();
                assert!(until(20_000, |m| {
                    let (with, without, rows) = seen(m);
                    with + without == rows
                }));
                println!(
                    "  the window's own thread {share:.1}%; {:.0}% of the places without a picture yet; \
                     all there {:.0} ms after the end; at most {most:.0} MiB",
                    bare as f64 / looks as f64 * 100.,
                    (now() - end) * 1000.
                )
            }
            t.print()
        }
        let hwnd = manager(|m| m.windows[0].hwnd).unwrap();
        settle(1500);
        println!("standing still {:.1} MiB", mib());
        // The card has gone long before a window rests.
        manager(|m| {
            m.turns.cards = true;
            m.turns.calm_down()
        });
        assert!(until(8000, |m| m.engine.warp));
        settle(500);
        weigh::say("without the card");
        manager(|m| m.touched = now() - REST - 1.);
        assert!(until(3000, |m| m.rested));
        settle(200);
        weigh::say("at rest");
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWMINNOACTIVE);
        }
        settle(1500);
        println!("minimized {:.1} MiB", mib());
        leave()
    })
}
