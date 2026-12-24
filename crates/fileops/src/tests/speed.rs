//! Section 15 of the safety rules: the same files with our engine and with
//! Windows', in turn, on this PC.
use super::{
    worker::{report, worker, Window},
    world::*,
};
use crate::{guard::*, lab::*, plan::*, real::Real, sys::*, talk::Hear};
use std::{
    fs,
    io::Write,
    time::{Duration, Instant},
};

const ROUNDS: usize = 3;

/// Bytes that no disk can make smaller.
fn noise(dice: &mut Dice, size: usize) -> Vec<u8> {
    (0..size.div_ceil(8))
        .flat_map(|_| dice.below(u64::MAX).to_le_bytes())
        .take(size)
        .collect()
}
/// 10,000 files of 0.5 to 16 KB in 100 folders, as in research/shell.md 2.1.
fn small(room: &Room, at: &str) {
    let mut dice = Dice(7);
    for n in 0..10_000 {
        let dir = room.at(&format!("{at}/{}", n / 100));
        if n % 100 == 0 {
            fs::create_dir_all(&dir).unwrap()
        }
        let size = 512 + dice.below(15_872) as usize;
        fs::write(dir.join(format!("{n}.txt")), noise(&mut dice, size)).unwrap()
    }
}
fn large(room: &Room, at: &str) {
    fs::create_dir_all(room.at(at)).unwrap();
    let mut dice = Dice(9);
    let mut f = fs::File::create(room.at(&format!("{at}/large.bin"))).unwrap();
    for _ in 0..2000 {
        // New in every part, or the disk would notice.
        f.write_all(&noise(&mut dice, 1 << 10)).unwrap();
        f.write_all(&vec![dice.below(256) as u8; (1 << 20) - (1 << 10)])
            .unwrap();
    }
    f.sync_all().unwrap();
}
fn millis(mut f: impl FnMut()) -> u128 {
    let start = Instant::now();
    f();
    start.elapsed().as_millis()
}
/// A folder to another one of this name, through Windows' engine as Explorer
/// uses it, without its window.
fn by_windows(sys: &Real, room: &Room, from: &str, to: &str) {
    let home = sys.folder(room.path(), Will::Change).unwrap();
    let r = sys.shell(
        &[Order::Copy {
            from: (&home, &name(from)),
            to: (&home, &name(to)),
        }],
        false,
        &|_, _| true,
        &|_| true,
    );
    assert!(r[0].is_ok(), "{r:?}");
}
fn turns(what: &str, make: fn(&Room, &str)) {
    let room = Room::new("speed");
    make(&room, "a");
    fs::create_dir(room.at("b")).unwrap();
    // The second drive is pretended: both are this one, for either engine.
    let rules = Rules {
        threads: 4,
        quick: false,
        ..two_drives(&room)
    };
    let world = World::new(&room, rules).unwrap();
    let windows = Real::new(Guard::only(room.path()).unwrap());
    let mut all = [const { Vec::new() }; 5];
    for _ in 0..ROUNDS {
        all[0].push(millis(|| {
            let r = world
                .job(&Ask::Copy(vec![room.at("a")], room.at("b"), false), replace)
                .unwrap();
            assert!(r.all_done());
        }));
        fs::remove_dir_all(room.at("b/a")).unwrap();
        let time = millis(|| by_windows(&windows, &room, "a", "w"));
        all[1].push(time);
        // Windows is done before the disk is, and we are not.
        if let Ok(f) = fs::File::options().write(true).open(room.at("w/large.bin")) {
            all[4].push(time + millis(|| f.sync_all().unwrap()))
        }
        fs::remove_dir_all(room.at("w")).unwrap();
        all[2].push(millis(|| {
            let r = world
                .job(&Ask::Move(vec![room.at("a")], room.at("b")), replace)
                .unwrap();
            assert!(r.all_done());
        }));
        fs::rename(room.at("b/a"), room.at("a")).unwrap();
        // What a move to another drive is made of. Its own delete was slower
        // than this one (research/shell.md 2.1).
        all[3].push(millis(|| {
            by_windows(&windows, &room, "a", "w");
            fs::remove_dir_all(room.at("a")).unwrap()
        }));
        // Not on the disk yet, and the next one would have to wait for that.
        if let Ok(f) = fs::File::options().write(true).open(room.at("w/large.bin")) {
            f.sync_all().unwrap()
        }
        fs::rename(room.at("w"), room.at("a")).unwrap();
    }
    for (who, all) in [
        "copied by us",
        "copied by Windows",
        "moved by us",
        "moved by Windows",
        "copied by Windows and flushed",
    ]
    .into_iter()
    .zip(&mut all)
    .filter(|(_, all)| !all.is_empty())
    {
        all.sort();
        println!(
            "{what}, {who}: {} ms ({} to {})",
            all[ROUNDS / 2],
            all[0],
            all[ROUNDS - 1]
        );
    }
}
/// What it costs that a window hears of every batch from the inside: the same
/// job through the worker with two windows, and with nobody who watches.
#[test]
#[ignore = "a measurement, for a PC with nothing else to do"]
fn speed_with_somebody_who_watches() {
    let room = Room::new("watched");
    small(&room, "a");
    fs::create_dir(room.at("b")).unwrap();
    let rules = || Rules {
        threads: 4,
        quick: false,
        ..two_drives(&room)
    };
    let ask = || Ask::Copy(vec![room.at("a")], room.at("b"), false);
    let (mut alone, mut watched, mut words) = (vec![], vec![], 0);
    for _ in 0..ROUNDS {
        let world = World::new(&room, rules()).unwrap();
        alone.push(millis(|| {
            assert!(world.job(&ask(), replace).unwrap().all_done())
        }));
        drop(world);
        fs::remove_dir_all(room.at("b/a")).unwrap();
        let (_, w) = worker(&room, rules(), 300);
        let (one, other) = (Window::of(&room), Window::of(&room));
        other.client.resume();
        watched.push(millis(|| {
            let n = one.client.ask(ask());
            assert_eq!(report(one.next_end(n)).done, 10_101)
        }));
        let heard = std::iter::from_fn(|| other.any(Duration::from_millis(100)));
        words += heard.filter(|h| matches!(h.1, Hear::Progress(..))).count();
        drop((one, other));
        w.join().unwrap().unwrap();
        fs::remove_dir_all(room.at("b/a")).unwrap();
    }
    println!("10,000 small files: {alone:?} ms alone, {watched:?} ms watched, {words} words");
}
#[test]
#[ignore = "a measurement, for a PC with nothing else to do"]
fn speed_of_many_small_files() {
    turns("10,000 small files", small)
}
#[test]
#[ignore = "a measurement, for a PC with nothing else to do"]
fn speed_of_a_large_file() {
    turns("one file of 2 GB", large)
}
