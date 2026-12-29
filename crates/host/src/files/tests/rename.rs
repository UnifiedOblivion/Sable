//! New names, written in a real window and given by a stand-in for the engine.
use super::super::{
    ime::Made,
    menu::Hands,
    spoken::{asked, tree, NAMES},
};
use super::*;
use crate::access::{Element, Tree};
use ::files::{
    batch,
    menu::{Can, Change, Refusal},
    Key, Mods,
};
use std::{cell::Cell, rc::Rc};

/// Renames as the engine will: on a thread of its own, in two steps, so that
/// files can take each other's names, and with a word about it afterwards. It
/// goes nowhere but into the folder of its test.
struct Writer {
    folder: PathBuf,
    post: Post,
    /// The file that another program is using.
    busy: Option<&'static str>,
    /// How many changes it was asked for.
    changes: Rc<Cell<usize>>,
}
impl Hands for Writer {
    fn can(&self) -> Can {
        Can {
            rename: true,
            ..Default::default()
        }
    }
    fn change(&mut self, _: HWND, what: Change) {
        let Change::Rename(number, pairs) = what else {
            panic!("{what:?}")
        };
        self.changes.set(self.changes.get() + 1);
        let (folder, post, busy) = (self.folder.clone(), self.post.clone(), self.busy);
        std::thread::spawn(move || {
            let mut refused = vec![];
            let mut moved = vec![];
            for (i, (from, name)) in pairs.into_iter().enumerate() {
                assert_eq!(from.parent(), Some(&*folder));
                if busy.is_some_and(|b| from.ends_with(b)) {
                    refused.push((from, Refusal::Busy));
                    continue;
                }
                let between = folder.join(format!("between {i}"));
                std::fs::rename(&from, &between).unwrap();
                moved.push((between, folder.join(name)))
            }
            for (between, to) in moved {
                assert!(!to.exists());
                std::fs::rename(between, to).unwrap()
            }
            post.send(News::Renamed(number, refused))
        });
    }
}
/// A window with these files, and somebody who can rename them.
fn begin(files: &[&str], busy: Option<&'static str>) -> (Scratch, HWND, Rc<Cell<usize>>) {
    let dir = Scratch::new("rename");
    files.iter().for_each(|name| drop(dir.file(name)));
    let hwnd = open(&dir.0, Preferences::default());
    let changes = Rc::new(Cell::new(0));
    let writer = |m: &mut Manager| Writer {
        folder: dir.0.clone(),
        post: m.post.clone(),
        busy,
        changes: changes.clone(),
    };
    manager(|m| m.menus.hands = Box::new(writer(m)));
    assert!(until(5000, |m| is_there(m) && !names(m).is_empty()));
    (dir, hwnd, changes)
}
fn write(hwnd: HWND, text: &str) {
    for unit in text.encode_utf16() {
        unsafe { PostMessageW(Some(hwnd), WM_CHAR, WPARAM(unit as usize), LPARAM(1)).unwrap() }
    }
}
/// The files as they are called on the screen, from top to bottom.
fn called(m: &Manager) -> Vec<String> {
    let f = m.windows[0].files.pane().folder.as_ref().unwrap();
    let name = |i: &u32| f.shown(*i).into_owned();
    f.rows.iter().map(name).collect()
}
fn on_disk(dir: &Scratch) -> Vec<String> {
    let all = std::fs::read_dir(&dir.0).unwrap();
    let name = |e: std::io::Result<std::fs::DirEntry>| e.unwrap().file_name();
    let mut all: Vec<_> = all.map(|e| name(e).into_string().unwrap()).collect();
    all.sort();
    all
}
fn written(m: &Manager) -> Option<String> {
    let n = m.windows[0].files.naming()?;
    Some(n.field.seen().text.into_owned())
}
fn heard(m: &Manager) -> Tree {
    tree(&m.windows[0].files, (0, 0))
}
fn focused(t: &Tree) -> &Element {
    let on = t.focus.unwrap();
    t.items.iter().find(|e| e.id == on).unwrap()
}

#[test]
fn opening_a_folder_from_elsewhere_leaves_an_unfinished_name_alone() {
    on_stage(|| {
        let (dir, hwnd, changes) = begin(&["a.txt", "b.txt"], None);
        press(hwnd, VK_DOWN);
        press(hwnd, VK_F2);
        assert!(until(2000, |m| written(m).is_some()));
        write(hwnd, "draft");
        assert!(until(2000, |m| written(m).as_deref() == Some("draft.txt")));
        let post = manager(|m| {
            m.chosen.tabs = true;
            m.post.clone()
        })
        .unwrap();
        // Both the matching folder and the last window would lead to the edit.
        let select = Ask::Select {
            folder: dir.0.clone(),
            names: vec!["b.txt".into()],
        };
        let errand = Errand::within(Duration::from_secs(5));
        let other = beside(|| post.show(select, errand)).unwrap();
        assert_ne!(other, hwnd.0 as isize);
        manager(|m| {
            assert_eq!(written(m).as_deref(), Some("draft.txt"));
            assert_eq!(m.windows[0].files.tabs.len(), 1);
            assert_eq!(m.windows[1].hwnd.0 as isize, other)
        });
        assert_eq!(changes.get(), 0);
        leave()
    })
}

#[test]
fn a_name_is_written_and_the_file_goes_to_its_new_place() {
    on_stage(|| {
        let (dir, hwnd, changes) = begin(&["a.txt", "b.txt", "c.txt", "d.txt"], None);
        press(hwnd, VK_DOWN);
        press(hwnd, VK_F2);
        assert!(until(2000, |m| written(m).as_deref() == Some("a.txt")));
        write(hwnd, "x");
        // The next one is asked for its name, and nothing has moved.
        press(hwnd, VK_TAB);
        assert!(until(2000, |m| written(m).as_deref() == Some("b.txt")));
        assert!(until(3000, |_| on_disk(&dir).contains(&"x.txt".into())));
        settle(700);
        let order = ["x.txt", "b.txt", "c.txt", "d.txt"];
        assert_eq!(manager(|m| called(m)).unwrap(), order);
        // The last one is written, and all of them are sorted anew.
        write(hwnd, "y");
        press(hwnd, VK_RETURN);
        let order = ["c.txt", "d.txt", "x.txt", "y.txt"];
        assert!(until(5000, |m| names(m) == order));
        assert_eq!(
            (on_disk(&dir), changes.get()),
            (order.map(String::from).into(), 2)
        );
        manager(|m| {
            let f = m.windows[0].files.pane().folder.as_ref().unwrap();
            assert_eq!((f.cursor_row(), f.given().len()), (Some(3), 0));
            assert_eq!(focused(&heard(m)).name, "y.txt")
        });
        leave()
    })
}

#[test]
fn a_file_in_use_keeps_its_name_and_says_so() {
    on_stage(|| {
        let (dir, hwnd, _) = begin(&["a.txt", "b.txt"], Some("a.txt"));
        press(hwnd, VK_DOWN);
        press(hwnd, VK_F2);
        assert!(until(2000, |m| written(m).is_some()));
        write(hwnd, "new");
        press(hwnd, VK_RETURN);
        // The box is back with what was written in it.
        let note = |m: &Manager| m.windows[0].files.naming().and_then(|n| n.note.clone());
        let why = words::refused(Refusal::Busy, "");
        // A reader hears of it with the next picture.
        assert!(until(3000, |m| note(m).as_ref() == Some(&why)
            && !m.windows[0].dirty));
        manager(|m| {
            assert_eq!(written(m).as_deref(), Some("new.txt"));
            let t = heard(m);
            let on = focused(&t);
            assert_eq!((&*on.name, &on.help), (words::NEW_NAME, &why));
            assert_eq!(on.value.as_deref(), Some("new.txt"))
        });
        press(hwnd, VK_ESCAPE);
        assert!(until(2000, |m| written(m).is_none()));
        assert_eq!(manager(|m| called(m)).unwrap(), ["a.txt", "b.txt"]);
        assert_eq!(on_disk(&dir), ["a.txt", "b.txt"]);
        leave()
    })
}

/// The letters of an input method stand in the box while they are put
/// together, and are written when it is done with them.
#[test]
fn an_input_method_writes_in_the_box() {
    on_stage(|| {
        let (dir, hwnd, _) = begin(&["a.txt", "b.txt"], None);
        press(hwnd, VK_DOWN);
        press(hwnd, VK_F2);
        assert!(until(2000, |m| written(m).is_some() && !m.windows[0].dirty));
        let made = |done: &str, text: &str, caret: usize| Made {
            done: done.chars().collect(),
            text: text.into(),
            caret,
        };
        frame::put_together(hwnd, made("", "にh", 4));
        assert_eq!(
            manager(|m| written(m)).flatten().as_deref(),
            Some("にh.txt")
        );
        // The caret stands behind them, where the list of choices goes.
        settle(50);
        let caret = |m: &Manager| m.windows[0].files.caret_at().unwrap().0;
        let behind = manager(|m| caret(m)).unwrap();
        frame::put_together(hwnd, made("", "にほん", 0));
        settle(50);
        assert!(manager(|m| caret(m)).unwrap() < behind);
        frame::put_together(hwnd, made("日本", "", 0));
        assert_eq!(
            manager(|m| written(m)).flatten().as_deref(),
            Some("日本.txt")
        );
        // Dropped, and nothing of it stays.
        frame::put_together(hwnd, made("", "ご", 3));
        unsafe { PostMessageW(Some(hwnd), WM_IME_ENDCOMPOSITION, WPARAM(0), LPARAM(0)).unwrap() }
        assert!(until(2000, |m| written(m).as_deref() == Some("日本.txt")));
        // A sign that Windows sends in two halves.
        write(hwnd, "😀");
        press(hwnd, VK_RETURN);
        assert!(until(3000, |_| on_disk(&dir).contains(&"日本😀.txt".into())));
        leave()
    })
}

#[test]
fn many_files_get_their_names_as_one_change() {
    on_stage(|| {
        let (dir, hwnd, changes) = begin(&["n1.txt", "n2.txt", "n3.txt", "other.txt"], None);
        // All but the last.
        manager(|m| {
            let shift = Mods {
                shift: true,
                ..Default::default()
            };
            let f = &mut m.windows[0].files;
            f.key(Key::Home, Mods::default(), false);
            f.key(Key::Down, shift, false);
            f.key(Key::Down, shift, false)
        });
        press(hwnd, VK_F2);
        assert!(until(2000, |m| m.windows[0].files.batch().is_some()
            && !m.windows[0].moving
            && !m.windows[0].dirty));
        // Somebody who does not see it writes in the fields by their names.
        let put = |field: usize, text: &str| {
            manager(|m| {
                let f = &mut m.windows[0].files;
                let t = tree(f, (0, 0));
                let is = |e: &&Element| e.name == words::BATCH[field] && e.value.is_some();
                let id = t.items.iter().find(is).unwrap().id;
                asked(f, id, crate::access::Verb::Write(text.into()));
                m.windows[0].dirty = true
            });
        };
        let drawn = || assert!(until(3000, |m| !m.windows[0].dirty));
        put(0, "other");
        put(1, "2");
        drawn();
        manager(|m| {
            assert_eq!(m.showing(&dir.0), None);
            assert_eq!(m.used_last(), None)
        });
        let lines = |m: &Manager| {
            let t = heard(m);
            let list = t.items.iter().position(|e| e.id == NAMES);
            let on = t.items.iter().filter(|e| Some(e.parent) == list);
            on.map(|e| (e.name.clone(), e.help.clone()))
                .collect::<Vec<_>>()
        };
        let all = manager(|m| lines(m)).unwrap();
        assert_eq!(
            all[0],
            (words::renamed("n1.txt", "other (2).txt"), "".into())
        );
        // One name for two of them is refused before anything is done.
        put(0, "n*");
        put(2, "n1");
        put(3, "n2");
        drawn();
        let all = manager(|m| lines(m)).unwrap();
        let twice = words::bad_line(::files::names::Bad::Twice);
        assert_eq!(all[0], (words::renamed("n1.txt", "nn2.txt"), twice.into()));
        press(hwnd, VK_RETURN);
        settle(100);
        assert_eq!(changes.get(), 0);
        // Each takes the name the next one has now.
        put(2, "");
        put(3, "");
        put(0, "n?");
        drawn();
        manager(|m| {
            let t = heard(m);
            let mut ids: Vec<i32> = t.items.iter().map(|e| e.id).collect();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), t.items.len());
            assert_eq!(focused(&t).name, words::BATCH[0]);
            let on = m.windows[0].files.batch().unwrap().on();
            assert_eq!(on, Some(batch::Press::Field(0)))
        });
        press(hwnd, VK_RETURN);
        let after = ["n2.txt", "n3.txt", "n4.txt", "other.txt"];
        assert!(until(5000, |m| names(m) == after));
        assert_eq!(
            (on_disk(&dir), changes.get()),
            (after.map(String::from).into(), 1)
        );
        let read = |name: &str| std::fs::read_to_string(dir.0.join(name)).unwrap();
        assert_eq!(read("n2.txt") + &read("n4.txt"), "n1.txtn3.txt");
        // The three stay chosen under their new names.
        assert!(until(2000, |m| {
            let f = m.windows[0].files.pane().folder.as_ref().unwrap();
            f.chosen.count() == 3 && f.given().is_empty()
        }));
        leave()
    })
}

/// While nobody can rename, F2 does nothing at all.
#[test]
fn without_an_engine_no_name_is_written() {
    on_stage(|| {
        let dir = Scratch::new("rename-none");
        dir.file("a.txt");
        let hwnd = open(&dir.0, Preferences::default());
        assert!(until(5000, is_there));
        press(hwnd, VK_DOWN);
        press(hwnd, VK_F2);
        settle(200);
        assert!(!manager(|m| m.windows[0].files.gives_names()).unwrap());
        leave()
    })
}
