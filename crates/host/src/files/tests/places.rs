//! Home, This PC and the bin in a real window. The pinned folders, the drives
//! and the bin are those of this PC, so they are counted here and never named.
use super::*;
use ::files::{
    menu::{Can, Change},
    Loaded,
};
use platform_win::listing::{Binned, Drive, DriveKind, Ejected, Listing};
use std::sync::Arc;

fn is_page(m: &mut Manager) -> bool {
    let w = &m.windows[0];
    w.waits.is_none() && w.files.pane().page.is_some() && !w.dirty
}
fn place(m: &Manager) -> Option<Place> {
    Place::of(&m.windows[0].files.pane().path)
}
/// Go somewhere in the first window, and draw it.
fn go(m: &mut Manager, path: &Path) {
    let w = &mut m.windows[0];
    w.files.now = now();
    w.files.show(path, vec![]);
    w.dirty = true;
    let hwnd = w.hwnd;
    m.serve(hwnd)
}

#[test]
fn a_page_is_there_at_once_and_follows_the_drives() {
    on_stage(|| {
        let from = Instant::now();
        let hwnd = begin(Ask::Home, Preferences::default());
        assert!(until(2000, is_page));
        let took = from.elapsed();
        assert!(unsafe { IsWindowVisible(hwnd) }.as_bool());
        assert!(until(2000, |m| !m.shared.borrow().drives.is_empty()));
        manager(|m| {
            let f = &m.windows[0].files;
            assert!(f.pane().going.is_none() && f.pane().folder.is_none());
            assert_eq!(place(m), Some(Place::Home));
            // Nothing is watched for it, and nothing is read.
            assert!(m.watched.is_empty())
        });
        assert!(until(2000, |m| {
            let shared = m.shared.borrow();
            let all = shared.pins.len() + shared.drives.len() + shared.used.len();
            all > 0 && m.windows[0].files.layout.panes[0].cells.len() == all
        }));
        println!("Home after {:.0} ms", took.as_secs_f64() * 1e3);
        // A drive comes, one goes there, and it is pulled out.
        let post = manager(|m| m.post.clone()).unwrap();
        let before = manager(|m| m.shared.borrow().drives.clone()).unwrap();
        let free = |l: &char| before.iter().all(|d| d.letter != *l) && *l != 'D';
        let letter = ('G'..='Z').rev().find(free).unwrap();
        let root = PathBuf::from(format!("{letter}:\\"));
        let stick = Drive {
            root: root.clone(),
            letter,
            label: "A stick".into(),
            kind: DriveKind::Removable,
            room: Some((1 << 30, 1 << 34)),
            comes_out: true,
        };
        let with = [&before[..], &[stick]].concat();
        post.send(News::Drives(with.clone()));
        let is = |n: usize| move |m: &mut Manager| m.shared.borrow().drives.len() == n;
        assert!(until(2000, is(with.len())));
        manager(|m| go(m, &root));
        let there = |m: &mut Manager| m.windows[0].files.pane().bound_for() == root;
        assert!(until(2000, there));
        post.send(News::Drives(before.clone()));
        assert!(until(2000, |m| place(m) == Some(Place::Pc)));
        manager(|m| {
            let f = &m.windows[0].files;
            let gone = words::drive_gone(&words::drive("A stick", letter));
            assert_eq!(f.status(), (gone, true));
            assert_eq!(m.shared.borrow().drives.len(), before.len())
        });
        // What was known of the others is still known, for they answer slowly.
        let known = |m: &Manager| {
            let shared = m.shared.borrow();
            let same = |a: &Drive| shared.drives.iter().any(|b| b.root == a.root);
            before.iter().all(same)
        };
        assert_eq!(manager(|m| known(m)), Some(true));
        // At rest a page wakes nothing.
        manager(|m| {
            m.windows[0].files.note = None;
            m.touched = now() - REST - 1.
        });
        assert!(until(3000, |m| m.rested && m.plan().1.is_none()));
        leave()
    })
}

/// No drive is asked to go here. A folder of the test's own is taken for one.
#[test]
fn a_drive_that_is_to_go_is_held_by_nobody_here() {
    on_stage(|| {
        let dir = mixed("goes", 12);
        let hwnd = open(&dir.0, Preferences::default());
        let on = |m: &mut Manager| is_there(m) && m.watched.iter().any(Watched::is_on);
        assert!(until(5000, on));
        let post = manager(|m| m.post.clone()).unwrap();
        let ejecting = || {
            manager(|m| {
                m.shared.borrow_mut().ejecting.push(dir.0.clone());
                m.watch();
                assert!(m.watched.is_empty())
            })
        };
        ejecting();
        // Without its watch, the folder itself can go.
        let moved = dir.0.with_extension("moved");
        std::fs::rename(&dir.0, &moved).unwrap();
        std::fs::rename(&moved, &dir.0).unwrap();
        let held = Ejected::Held(vec!["Paint".into()]);
        let answer = |how| post.send(News::Ejected(hwnd.0 as isize, dir.0.clone(), how));
        answer(held.clone());
        assert!(until(5000, on), "it is watched again");
        manager(|m| {
            assert!(m.shared.borrow().ejecting.is_empty());
            let f = &m.windows[0].files;
            let said = words::ejected(&f.name_of(&dir.0), &held);
            assert_eq!(f.status(), (said, true));
            assert!(f.pane().folder.is_some())
        });
        ejecting();
        answer(Ejected::Done);
        assert!(until(2000, |m| place(m) == Some(Place::Pc)));
        assert_eq!(manager(|m| m.watched.is_empty()), Some(true));
        leave()
    })
}

/// The buttons of the window with the messages Windows sends for a mouse.
/// Nothing but the press itself wakes it for the list of an arrow.
#[test]
fn an_arrow_is_clicked_or_held_down_for_its_list() {
    on_stage(|| {
        let dir = mixed("held", 6);
        let hwnd = open(&dir.0, Preferences::default());
        assert!(until(5000, is_there));
        manager(|m| go(m, &Place::Pc.path()));
        manager(|m| go(m, &Place::Home.path()));
        let drawn = |m: &mut Manager| !m.windows[0].dirty && !m.windows[0].moving;
        assert!(until(2000, drawn));
        let arrow = manager(|m| m.windows[0].files.control(Spot::Back).unwrap().at).unwrap();
        let scale = frame::scale(hwnd);
        let at = |r: ::files::Rect| {
            let (x, y) = ((r.x + r.w / 2.) * scale, r.mid() * scale);
            LPARAM((y as isize) << 16 | x as isize)
        };
        let send = |msg, at| unsafe { PostMessageW(Some(hwnd), msg, WPARAM(1), at).unwrap() };
        send(WM_LBUTTONDOWN, at(arrow));
        send(WM_LBUTTONUP, at(arrow));
        assert!(until(1000, |m| place(m) == Some(Place::Pc)), "a click");
        manager(|m| go(m, &Place::Home.path()));
        assert!(until(2000, drawn));
        send(WM_LBUTTONDOWN, at(arrow));
        let listed = |m: &mut Manager| m.windows[0].files.listed() == Some(Spot::Back);
        assert!(!until(350, listed), "it came too early");
        assert!(until(5000, listed));
        assert!(until(5000, drawn));
        let line = manager(|m| m.windows[0].files.control(Spot::Choice(1)).unwrap().at);
        send(WM_LBUTTONUP, at(line.unwrap()));
        assert!(until(5000, is_there));
        manager(|m| {
            let pane = m.windows[0].files.pane();
            assert_eq!((pane.path.as_path(), pane.forward.len()), (&*dir.0, 2))
        });
        leave()
    })
}

/// Keeps what it is asked for, and does none of it.
struct Stand(Rc<RefCell<Vec<Change>>>);
impl menu::Hands for Stand {
    fn can(&self) -> Can {
        Can {
            bin: true,
            ..Default::default()
        }
    }
    fn change(&mut self, _: HWND, what: Change) {
        self.0.borrow_mut().push(what)
    }
}
#[test]
fn the_bin_is_read_and_its_acts_are_asked_of_the_engine() {
    let has_folder = !platform_win::listing::bin_folders().is_empty();
    on_stage(move || {
        let hwnd = begin(Ask::Place(ask::Place::Bin), Preferences::default());
        assert!(until(10_000, is_there));
        let count = manager(|m| {
            let f = m.windows[0].files.pane().folder.as_ref().unwrap();
            assert_eq!(f.path, Place::Bin.path());
            // Each of them knows where it was.
            assert!((0..f.list.len()).all(|i| f.list.binned(i).is_some()));
            f.list.len()
        });
        println!("{} in the bin", count.unwrap());
        assert!(until(5000, |m| m.watched.iter().any(Watched::hears_bin)));
        if has_folder {
            assert!(manager(|m| m.watched.iter().any(Watched::is_on)).unwrap());
        }
        // Deliver the first change without putting anything in the real bin.
        let list = |m: &Manager| {
            m.windows[0]
                .files
                .pane()
                .folder
                .as_ref()
                .unwrap()
                .list
                .clone()
        };
        let (hub, before) = manager(|m| (HWND(m.post.hub as _), list(m))).unwrap();
        frame::tell(hub, frame::Event::Bin);
        assert!(until(5000, |m| is_there(m) && !Arc::ptr_eq(&before, &list(m))));
        // Another bin, made by hand, so that nothing here is anybody's.
        let answer = |m: &mut Manager| {
            let w = &mut m.windows[0];
            w.files.show(&Place::Home.path(), vec![]);
            w.files.wants();
            w.files.show(&Place::Bin.path(), vec![]);
            let read = |want| match want {
                Want::Read { ticket, sort, .. } => Some((ticket, sort)),
                _ => None,
            };
            let (ticket, sort) = w.files.wants().into_iter().find_map(read).unwrap();
            let files = [(r"C:\Work\b.txt", 5, 40, 0), (r"C:\Work\c.txt", 5, 30, 0)];
            let list = Listing::sample_bin(files);
            let names = Arc::new(listing::by_name(&list));
            let l = Loaded {
                path: Place::Bin.path(),
                order: Arc::new(listing::arranged(&list, &names, sort, &[])),
                list: Arc::new(list),
                names,
                groups: None,
                sort,
                at: None,
                free: None,
            };
            assert!(w.files.loaded(ticket, Ok(l)));
            m.serve(hwnd)
        };
        let run = |command: &str| {
            manager(|m| {
                let can = m.menus.can();
                let w = &mut m.windows[0];
                w.files.can = can;
                w.files.lay();
                w.files.write_path(Some(command));
                let n = w.files.address.as_ref().unwrap().choices.len();
                if n > 0 {
                    w.files.key(::files::Key::Enter, input::mods(), false)
                } else {
                    w.files.leave_address()
                }
                m.serve(hwnd);
                n
            })
        };
        manager(answer);
        assert_eq!(run(">empty recycle"), Some(0), "nobody could do it");
        let asked = Rc::new(RefCell::new(vec![]));
        manager(|m| {
            m.menus.hands = Box::new(Stand(asked.clone()));
            m.windows[0]
                .files
                .key(::files::Key::Home, input::mods(), false)
        });
        assert_eq!(run(">restore sel"), Some(1));
        assert_eq!(run(">empty recycle"), Some(1));
        let asked = asked.borrow();
        let [Change::Restore(what), Change::EmptyBin] = &asked[..] else {
            panic!("{asked:?}")
        };
        let from = |b: &Binned| b.from.clone();
        let from: Vec<PathBuf> = what.iter().map(from).collect();
        assert_eq!(from, [PathBuf::from(r"C:\Work\b.txt")]);
        leave()
    })
}

/// How long the first page takes, and what Windows' own list costs. By name.
#[test]
#[ignore = "Measures"]
fn what_a_page_costs() {
    on_stage(|| {
        for ask in [Ask::Home, Ask::Place(ask::Place::ThisPc)] {
            let from = Instant::now();
            begin(ask, Preferences::default());
            let begun = from.elapsed();
            assert!(until(3000, is_page));
            let shown = from.elapsed();
            assert!(until(3000, |m| !m.shared.borrow().pins.is_empty()));
            println!(
                "begun {begun:?}, shown {shown:?}, pins {:?}",
                from.elapsed()
            );
            leave()
        }
    });
    for _ in 0..3 {
        let from = Instant::now();
        let quick = std::thread::spawn(listing::quick).join().unwrap();
        let n = quick.map(|q| (q.pins.len(), q.used.len()));
        println!("quick {:?}: {n:?}", from.elapsed())
    }
}
