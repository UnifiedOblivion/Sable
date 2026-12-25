//! What a search has found is changed by the real worker, on the disk of a
//! room: of three files with one name it is the one that was chosen.
use super::{apart::apart, *};
use ::files::Reach;

/// What is in each says where it was made.
const THREE: [&str; 3] = [
    "here/same.txt",
    "here/Old/same.txt",
    "here/Photos/2024/same.txt",
];
fn room(name: &str) -> Arc<Room> {
    let room = Room::new(name);
    for path in THREE {
        room.file(path, path);
    }
    room.folder("to");
    room
}
/// Look for a word below as well, by the keys.
fn look(word: &str) {
    key(Key::Letter('F'), CTRL);
    act(|f| f.write(word));
    key(Key::Letter('F'), CTRL)
}
/// Where the files are that are shown.
fn paths(m: &mut Manager) -> Vec<PathBuf> {
    let f = m.windows[0].files.pane().folder.as_ref();
    f.map_or(vec![], |f| f.rows.iter().map(|i| f.path_of(*i)).collect())
}
fn over(m: &mut Manager) -> bool {
    let p = m.windows[0].files.pane();
    p.is_found() && !p.looks_below()
}
/// The three are found, in a window on the folder above them.
fn found(room: &Arc<Room>) {
    open_in(room, "here");
    look("same");
    assert!(until(8000, over));
    act(|f| f.part = ::files::Part::List);
    assert_eq!(manager(paths).unwrap(), THREE.map(|p| room.at(p)))
}
fn choose_at(room: &Room, path: &str) {
    let all = manager(paths).unwrap();
    let row = all.iter().position(|p| *p == room.at(path)).unwrap();
    act(|f| f.reach_row(0, row, Reach::Only))
}
/// What lies on the disk by now of the three, each by what is in it.
fn left(room: &Room) -> Vec<&'static str> {
    let is = |path: &&str| room.at(path).exists() && room.read(path) == *path;
    THREE.into_iter().filter(is).collect()
}
fn comes(what: &str, is: impl FnMut(&mut Manager) -> bool) {
    let there = until(12_000, is);
    let how = |m: &mut Manager| format!("{}\n{:?}", how_it_is(m), paths(m));
    assert!(there, "{what}: {}", manager(how).unwrap())
}

#[test]
fn a_new_name_and_the_bin_reach_that_file_and_no_other() {
    on_stage(|| {
        for (i, path) in THREE.iter().enumerate() {
            let room = room("belowdeeds");
            found(&room);
            choose_at(&room, path);
            let others: Vec<&str> = THREE.into_iter().filter(|p| p != path).collect();
            // Its name.
            let new = path.replace("same", "new");
            key(Key::F(2), PLAIN);
            key(Key::Letter('A'), CTRL);
            act(|f| f.write("new.txt"));
            key(Key::Enter, PLAIN);
            comes("its name", |m| no_jobs(m) && room.at(&new).exists());
            assert_eq!(
                (left(&room), room.read(&new)),
                (others.clone(), (*path).into())
            );
            let mut now = THREE.map(|p| room.at(p));
            now[i] = room.at(&new);
            assert_eq!(manager(paths).unwrap(), now);
            // The step back, which goes by where it was.
            key(Key::Letter('Z'), CTRL);
            comes("its old name", |m| {
                no_jobs(m) && left(&room) == THREE && paths(m) == THREE.map(|p| room.at(p))
            });
            // Into the bin, and out of it.
            choose_at(&room, path);
            key(Key::Delete, PLAIN);
            comes("the bin", |m| no_jobs(m) && paths(m).len() == 2);
            assert_eq!(room.in_bin(), [room.at(path)]);
            assert_eq!(left(&room), others);
            assert!(!manager(paths).unwrap().contains(&room.at(path)));
            key(Key::Letter('Z'), CTRL);
            comes("out of the bin", |m| {
                no_jobs(m) && left(&room) == THREE && paths(m) == THREE.map(|p| room.at(p))
            });
            // For good.
            choose_at(&room, path);
            let chosen = act(|f| f.pane().folder.as_ref().map(|f| f.path_of(f.picked()[0])));
            ask(Change::Delete(vec![chosen.unwrap()]));
            comes("for good", |m| no_jobs(m) && paths(m).len() == 2);
            assert_eq!(left(&room), others);
            leave();
            room.end()
        }
    })
}
/// Many names at once, across folders: one change, and one step back.
#[test]
fn all_of_them_get_names_in_their_own_folders() {
    on_stage(|| {
        let room = room("belownames");
        found(&room);
        key(Key::Letter('A'), CTRL);
        let pairs = act(|f| {
            let f = f.pane().folder.as_ref().unwrap();
            let one = |i: u32| (f.path_of(i), "trip.txt".to_owned());
            f.picked().into_iter().map(one).collect()
        });
        ask(Change::Rename(7, pairs));
        let new = THREE.map(|p| p.replace("same", "trip"));
        comes("their names", |m| {
            no_jobs(m) && paths(m) == new.clone().map(|p| room.at(&p))
        });
        assert_eq!(new.clone().map(|p| room.read(&p)), THREE);
        key(Key::Letter('Z'), CTRL);
        comes("their old names", |m| {
            no_jobs(m) && left(&room) == THREE && paths(m) == THREE.map(|p| room.at(p))
        });
        leave();
        room.end()
    })
}
/// What was cut among the results is moved from its own folder, and is
/// faint until then.
#[test]
fn the_one_that_was_cut_is_moved_and_the_one_that_was_copied_is_copied() {
    apart(|| {
        for path in THREE {
            let room = room("belowcut");
            found(&room);
            // The window looks at what is new on the clipboard, and whoever
            // pastes in that moment may find it open. Here it does so only
            // where that is what is tried.
            let listens = |on| manager(|m| m.moving.as_mut().unwrap().clip.listen(on));
            let puts = |letter: char| {
                let was = platform_win::clipboard::sequence();
                key(Key::Letter(letter), CTRL);
                comes("the clipboard", |_| {
                    platform_win::clipboard::sequence() != was && platform_win::exchange::holds()
                })
            };
            let others: Vec<&str> = THREE.into_iter().filter(|p| *p != path).collect();
            choose_at(&room, path);
            puts('C');
            ask(Change::Paste(room.at("to")));
            comes("a copy", |m| no_jobs(m) && room.names("to") == ["same.txt"]);
            assert_eq!(
                (room.read("to/same.txt"), left(&room)),
                (path.into(), THREE.into())
            );
            std::fs::remove_file(room.at("to/same.txt")).unwrap();
            listens(true);
            puts('X');
            comes("it is faint", |m| {
                let f = m.windows[0].files.pane().folder.as_ref().unwrap();
                let faint = f.rows.iter().filter(|i| f.cut.has(**i));
                faint.map(|i| f.path_of(*i)).eq([room.at(path)])
            });
            listens(false);
            settle(100);
            ask(Change::Paste(room.at("to")));
            comes("it is moved", |m| no_jobs(m) && paths(m).len() == 2);
            assert_eq!(
                (room.read("to/same.txt"), left(&room)),
                (path.into(), others)
            );
            manager(|m| m.moving.as_mut().unwrap().clip.leave());
            leave();
            room.end()
        }
    })
}
/// Somebody else has thrown one away. Whoever uses it hears that, and it
/// leaves the list. The others stay.
#[test]
fn one_that_is_gone_says_so_when_it_is_used() {
    on_stage(|| {
        for opens in [false, true] {
            let room = room("belowgone");
            found(&room);
            let gone = THREE[1];
            choose_at(&room, gone);
            std::fs::remove_file(room.at(gone)).unwrap();
            if opens {
                // No test opens a file. This is what comes of it.
                manager(|m| {
                    let window = m.windows[0].hwnd.0 as isize;
                    let told = listing::Opened::Failed(2);
                    m.post.send(News::Opened(window, room.at(gone), told))
                });
            } else {
                ask(Change::Recycle(vec![room.at(gone)]))
            }
            comes("it leaves", |m| paths(m).len() == 2);
            let now = [THREE[0], THREE[2]].map(|p| room.at(p));
            assert_eq!(manager(paths).unwrap(), now);
            comes("it is said", |m| {
                let f = &m.windows[0].files;
                f.note.is_some() || f.doing().is_some_and(|d| !d.what.is_empty())
            });
            leave();
            room.end()
        }
    })
}
/// Two windows show the same results. What is done in one is seen in the
/// other as well.
#[test]
fn another_window_with_the_same_results_hears_of_it() {
    on_stage(|| {
        let room = room("belowtwo");
        found(&room);
        let second = manager(|m| m.ask(super::super::super::Ask::Folder(room.at("here"))));
        assert!(second.unwrap().is_ok());
        let there = |m: &mut Manager| {
            let w = &m.windows[1];
            w.waits.is_none() && w.files.pane().folder.is_some()
        };
        assert!(until(5000, there));
        manager(|m| {
            let hwnd = m.windows[1].hwnd;
            let f = &mut m.windows[1].files;
            f.now = now();
            f.key(Key::Letter('F'), CTRL, false);
            f.write("same");
            f.key(Key::Letter('F'), CTRL, false);
            m.serve(hwnd)
        });
        let in_other = |m: &mut Manager| {
            m.windows.swap(0, 1);
            let all = (over(m), paths(m));
            m.windows.swap(0, 1);
            all
        };
        let all = THREE.map(|p| room.at(p)).to_vec();
        comes("both", |m| in_other(m) == (true, all.clone()));
        choose_at(&room, THREE[2]);
        key(Key::Delete, PLAIN);
        comes("gone from both", |m| {
            no_jobs(m) && paths(m) == all[..2] && in_other(m).1 == all[..2]
        });
        assert_eq!(left(&room), THREE[..2]);
        leave();
        room.end()
    })
}
