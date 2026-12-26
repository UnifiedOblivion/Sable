//! Looking below the open folder, in a real window over real folders.
use super::*;
use ::files::{Deed, Key, Mods, Part, Reach};
use platform_win::listing::Opened;
use std::sync::atomic::Ordering::Relaxed;
mod review;

const PLAIN: Mods = Mods {
    ctrl: false,
    shift: false,
    alt: false,
};
const CTRL: Mods = Mods {
    ctrl: true,
    ..PLAIN
};
/// Do something in the first window as if a person did.
fn act<T>(f: impl FnOnce(&mut Files) -> T) -> T {
    manager(|m| {
        let hwnd = m.windows[0].hwnd;
        let files = &mut m.windows[0].files;
        files.now = now();
        files.lay();
        let done = f(files);
        m.windows[0].dirty = true;
        m.serve(hwnd);
        done
    })
    .unwrap()
}
fn key(key: Key, m: Mods) {
    act(|f| f.key(key, m, false))
}
fn look(word: &str) {
    key(Key::Letter('F'), CTRL);
    act(|f| f.write(word));
    key(Key::Letter('F'), CTRL)
}
/// Where what is shown lies, from the folder that was looked through.
fn ways(m: &mut Manager) -> Vec<String> {
    let p = m.windows[0].files.pane();
    let Some(f) = p.folder.as_ref() else {
        return vec![];
    };
    let way = |i: &u32| {
        let path = f.path_of(*i);
        let way = path.strip_prefix(&p.path).unwrap();
        way.to_string_lossy().into_owned()
    };
    f.rows.iter().map(way).collect()
}
fn over(m: &mut Manager) -> bool {
    let p = m.windows[0].files.pane();
    p.is_found() && !p.looks_below()
}
/// How many searches still go on.
fn hunts(m: &mut Manager) -> usize {
    std::sync::Arc::strong_count(&m.work.hunts) - 1
}
fn tree(name: &str, files: &[&str]) -> Scratch {
    let dir = Scratch::new(name);
    for file in files {
        let path = dir.0.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, file).unwrap()
    }
    dir
}

#[test]
fn files_of_the_folders_below_come_in_and_go_again() {
    on_stage(|| {
        let dir = tree(
            "below",
            &["same.txt", r"Old\same.txt", r"Photos\2024\same.txt", "x"],
        );
        open(&dir.0, Preferences::default());
        assert!(until(5000, is_there));
        look("same");
        let all = ["same.txt", r"Old\same.txt", r"Photos\2024\same.txt"];
        assert!(until(8000, |m| over(m) && ways(m) == all));
        assert_eq!(act(|f| f.tally()), "3 found");
        // They are not watched. F5 looks again.
        std::fs::create_dir(dir.0.join("New")).unwrap();
        std::fs::write(dir.0.join(r"New\same.txt"), "").unwrap();
        std::fs::remove_file(dir.0.join(r"Old\same.txt")).unwrap();
        settle(400);
        assert_eq!(manager(ways).unwrap(), all);
        key(Key::F(5), PLAIN);
        let now = ["same.txt", r"New\same.txt", r"Photos\2024\same.txt"];
        assert!(until(8000, |m| over(m) && ways(m) == now));
        // Escape brings the folder back, with what has come into it.
        key(Key::Escape, PLAIN);
        assert_eq!(manager(ways).unwrap(), ["same.txt"]);
        key(Key::Escape, PLAIN);
        let own = ["New", "Old", "Photos", "same.txt", "x"];
        assert!(until(5000, |m| ways(m) == own), "{:?}", manager(ways));
        assert_eq!(manager(hunts), Some(0));
        // Everything that was open is let go: the whole tree can be renamed.
        key(Key::Up, Mods { alt: true, ..PLAIN });
        assert!(until(5000, |m| m.windows[0].files.pane().path != dir.0));
        leave()
    })
}
/// Hidden folders, and one that leads elsewhere.
#[test]
fn a_hidden_folder_is_looked_through_once_hidden_files_are_shown() {
    on_stage(|| {
        let dir = tree("belowhidden", &["same.txt", r"secret\same.txt"]);
        let hidden = windows::core::HSTRING::from(dir.0.join("secret").as_path());
        unsafe {
            use windows::Win32::Storage::FileSystem::*;
            SetFileAttributesW(&hidden, FILE_ATTRIBUTE_HIDDEN).unwrap()
        }
        open(&dir.0, Preferences::default());
        assert!(until(5000, is_there));
        look("same");
        assert!(until(8000, |m| over(m) && ways(m) == ["same.txt"]));
        act(|f| f.act(Deed::Hidden));
        let both = ["same.txt", r"secret\same.txt"];
        assert!(until(8000, |m| over(m) && ways(m) == both));
        act(|f| f.act(Deed::Hidden));
        assert!(until(8000, |m| over(m) && ways(m) == ["same.txt"]));
        leave()
    })
}
/// The one that is opened is that of its own folder, and one that is gone
/// leaves the list and says so.
#[test]
fn what_cannot_be_opened_any_more_leaves_the_list() {
    on_stage(|| {
        let dir = tree("belowopen", &["same.txt", r"Old\same.txt"]);
        let hwnd = open(&dir.0, Preferences::default());
        assert!(until(5000, is_there));
        look("same");
        assert!(until(8000, |m| over(m) && ways(m).len() == 2));
        let gone = dir.0.join(r"Old\same.txt");
        std::fs::remove_file(&gone).unwrap();
        let told = News::Opened(hwnd.0 as isize, gone, Opened::Failed(2));
        manager(|m| m.post.send(told));
        assert!(until(5000, |m| ways(m) == ["same.txt"]));
        let note = manager(|m| m.windows[0].files.note.clone()).unwrap();
        assert_eq!(note.unwrap(), "same.txt is not here any more");
        leave()
    })
}
/// So many folders that a search takes a while: `n` times a hundred, with ten
/// files in each, of which one is called `same`.
fn crowd(name: &str, n: usize) -> Scratch {
    let dir = Scratch::new(name);
    std::thread::scope(|s| {
        for hand in 0..8 {
            let top = &dir.0;
            s.spawn(move || {
                for i in (hand..n * 100).step_by(8) {
                    let folder = top.join(format!("Part {}", i / 100));
                    let folder = folder.join(format!("Folder {i}"));
                    std::fs::create_dir_all(&folder).unwrap();
                    for k in 0..10 {
                        let word = if k == 0 { "same" } else { "photo" };
                        std::fs::File::create(folder.join(format!("{word} {k}.txt"))).unwrap();
                    }
                }
            });
        }
    });
    dir
}
/// Whoever goes on leaves no search behind, and what it had open is let go.
#[test]
fn a_search_ends_with_whatever_ends_it() {
    on_stage(|| {
        let (dir, other) = (crowd("belowends", 4), tree("belowelse", &["a.txt"]));
        let hwnd = open(&dir.0, Preferences::default());
        assert!(until(5000, is_there));
        type Ends<'a> = (&'static str, Box<dyn Fn() + 'a>);
        let root = dir.0.ancestors().last().unwrap().to_owned();
        let ways: [Ends; 5] = [
            ("Escape", Box::new(|| key(Key::Escape, PLAIN))),
            ("other words", Box::new(|| act(|f| f.write("x")))),
            (
                "another folder",
                Box::new(|| act(|f| f.show(&other.0, vec![]))),
            ),
            (
                "its drive is to be left alone",
                Box::new(|| {
                    let letter = root.to_string_lossy().chars().next().unwrap();
                    let told = News::Settings(None, None, vec![letter]);
                    manager(|m| m.post.send(told));
                    assert!(until(5000, |m| m.apart == [letter]));
                    manager(|m| m.apart.clear());
                }),
            ),
            (
                "its window",
                Box::new(|| unsafe {
                    PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap()
                }),
            ),
        ];
        for (what, end) in ways {
            if manager(|m| m.windows[0].files.pane().path != dir.0).unwrap() {
                act(|f| f.show(&dir.0, vec![]));
            }
            act(|f| {
                if f.pane().is_below() {
                    f.act(Deed::Below)
                }
                f.pane_mut().filter = Default::default();
                f.part = Part::List
            });
            assert!(until(5000, |m| {
                let p = m.windows[0].files.pane();
                p.path == dir.0 && p.folder.is_some() && p.going.is_none()
            }));
            look("same");
            // It goes on, or is over already where the PC is quick.
            assert_eq!(
                manager(|m| m.windows[0].files.pane().is_below()),
                Some(true)
            );
            end();
            assert!(until(8000, |m| hunts(m) == 0), "{what}");
            // Nothing of it comes after that.
            settle(100);
            let after = manager(|m| m.windows.first().map(|w| w.files.tickets().len()));
            assert!(
                matches!(after.unwrap(), None | Some(0)),
                "{what}: {after:?}"
            )
        }
        assert!(until(3000, |m| m.windows.is_empty()));
        // No folder is held by anybody.
        let to = dir.0.with_extension("moved");
        std::fs::rename(&dir.0, &to).unwrap();
        std::fs::rename(&to, &dir.0).unwrap();
        leave()
    })
}

/// Twenty thousand folders with two hundred thousand files. The window's
/// thread asks no drive, which stops a debug build, and gets no more than one
/// part a picture. What a person does meanwhile is done at once.
#[test]
#[ignore = "Makes 200,000 files. Run by name"]
fn a_search_through_many_folders_leaves_the_window_free() {
    let dir = crowd("belowmany", 200);
    on_stage(|| {
        open(&dir.0, Preferences::default());
        assert!(until(20_000, is_there));
        let pictures = |m: &mut Manager| m.windows[0].log.len();
        let parts = |m: &mut Manager| m.work.hunts.load(Relaxed);
        let (drawn, told) = (manager(pictures).unwrap(), manager(parts).unwrap());
        look("same");
        // Somebody chooses a file as soon as there are some, and goes on
        // through the list while more come.
        let count = |m: &mut Manager| m.windows[0].files.pane().folder.as_ref().unwrap().count();
        assert!(until(60_000, |m| {
            m.windows[0].files.pane().is_found() && count(m) > 200
        }));
        act(|f| f.reach_row(0, 100, Reach::Only));
        let mut steps = 0;
        let mut on = manager(chosen).unwrap();
        let mut stood = 0;
        while !manager(over).unwrap() {
            let (was, before) = (manager(chosen).unwrap(), manager(pictures).unwrap());
            assert_eq!(was, on, "what is chosen stays so");
            key(Key::Down, PLAIN);
            steps += 1;
            on = manager(chosen).unwrap();
            stood += usize::from(on == was);
            assert!(until(20_000, |m| pictures(m) > before || over(m)));
            settle(20)
        }
        let (drawn, told) = (
            manager(pictures).unwrap() - drawn,
            manager(parts).unwrap() - told,
        );
        assert_eq!(manager(count).unwrap(), 20_000);
        assert_eq!(manager(chosen).unwrap(), on);
        println!(
            "{told} parts, {drawn} pictures, {steps} keys, of which {stood} were at the end; {}",
            act(|f| f.tally())
        );
        assert!(told <= drawn + 1 && stood == 0);
        // More than it may find, and it says so.
        key(Key::Escape, PLAIN);
        look("photo");
        assert!(until(120_000, over));
        assert_eq!(manager(count).unwrap(), 100_000);
        println!("{}", act(|f| f.tally()));
        assert!(act(|f| f.tally()).starts_with("100,000 found. There are more"));
        // Ended in the middle: it is over long before all was seen.
        key(Key::Escape, PLAIN);
        look("same");
        let some = |m: &mut Manager| m.windows[0].files.pane().is_found();
        assert!(until(60_000, some));
        assert!(!manager(over).unwrap(), "the PC is too quick for this");
        key(Key::Escape, PLAIN);
        assert!(until(8000, |m| hunts(m) == 0));
        assert_eq!(manager(some), Some(false));
        leave()
    })
}
/// The path of the one file that is chosen.
fn chosen(m: &mut Manager) -> Option<PathBuf> {
    let f = m.windows[0].files.pane().folder.as_ref()?;
    let picked = f.picked();
    assert!(picked.len() <= 1);
    picked.first().map(|i| f.path_of(*i))
}
