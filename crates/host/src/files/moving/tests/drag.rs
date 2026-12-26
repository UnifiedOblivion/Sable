//! Drags that begin in a window of ours. Nobody's pointer is moved: a hand of
//! the test stands for Windows' loop and calls the windows as that does.
use super::{apart::pump, *};
use platform_win::exchange::{COPY, LINK, MOVE, NONE};
use windows::Win32::{
    Foundation::POINTL,
    System::{
        Com::IDataObject,
        Ole::{IDropTarget, DROPEFFECT},
        SystemServices::MODIFIERKEYS_FLAGS,
    },
    UI::Shell::IDataObjectAsyncCapability,
};

pub const LEFT: u32 = 1;
pub const RIGHT: u32 = 2;
pub const SHIFT_KEY: u32 = 4;
pub const CTRL_KEY: u32 = 8;
pub const ALT_KEY: u32 = 32;
const ANY: u32 = COPY | MOVE | LINK;

/// Windows keeps the picture of what is dragged once for a process, on
/// whatever thread. A person has one hand too, so one test drags after the
/// other.
fn dragging(test: impl FnOnce() + Send) {
    static HAND: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _hand = HAND.lock().unwrap_or_else(|e| e.into_inner());
    on_stage(test)
}

/// A place in a window, by what is there.
#[derive(Clone, Copy)]
pub enum At {
    /// The row of a file or a folder.
    Row(&'static str),
    /// Below all rows.
    Blank,
    /// Something with this name beside or above the list.
    Named(&'static str),
}
/// Where that is on the displays.
pub fn point(m: &Manager, window: usize, at: At) -> POINTL {
    let w = &m.windows[window];
    let f = &w.files;
    let list = f.layout.panes[f.at_pane()].list;
    let (x, y) = match at {
        At::Row(name) => {
            let folder = f.pane().folder.as_ref().unwrap();
            let is = |i: &u32| folder.list.shown(*i as usize) == name;
            let row = folder.rows.iter().position(is);
            let row = row.unwrap_or_else(|| panic!("there is no {name}"));
            let place = f.place(f.at_pane(), row);
            (place.x + 60., place.mid())
        }
        At::Blank => (list.x + 60., list.foot() - 60.),
        At::Named(name) => {
            let all = &f.layout.controls;
            let there = all.iter().find(|c| c.name.contains(name));
            let there = there.unwrap_or_else(|| {
                let all: Vec<_> = all.iter().map(|c| &c.name).collect();
                panic!("no {name} in {all:?}")
            });
            (there.at.x + there.at.w / 2., there.at.mid())
        }
    };
    let k = f.scale;
    let (x, y) = frame::on_screen(w.hwnd, ((x * k) as i32, (y * k) as i32));
    POINTL { x, y }
}
/// What is dragged, and the window it is over.
pub struct Held {
    pub object: IDataObject,
    pub target: IDropTarget,
    pub window: usize,
}
impl Held {
    pub fn new(object: &IDataObject, window: usize) -> Self {
        let target = |m: &mut Manager| m.windows[window].door.as_ref().unwrap().target.clone();
        Self {
            object: object.clone(),
            target: manager(target).unwrap(),
            window,
        }
    }
    fn at(&self, at: At) -> POINTL {
        manager(|m| point(m, self.window, at)).unwrap()
    }
    /// Over the window, or on over it. What a drop would do there.
    pub fn comes(&self, at: At, keys: u32) -> u32 {
        let mut effect = DROPEFFECT(ANY);
        let (at, keys) = (self.at(at), MODIFIERKEYS_FLAGS(keys));
        unsafe { self.target.DragEnter(&self.object, keys, at, &mut effect) }.unwrap();
        effect.0
    }
    pub fn goes_on(&self, at: At, keys: u32) -> u32 {
        let mut effect = DROPEFFECT(ANY);
        let (at, keys) = (self.at(at), MODIFIERKEYS_FLAGS(keys));
        unsafe { self.target.DragOver(keys, at, &mut effect) }.unwrap();
        effect.0
    }
    pub fn lands(&self, at: At, keys: u32) -> u32 {
        let mut effect = DROPEFFECT(ANY);
        // The button is up by then.
        let (at, keys) = (self.at(at), MODIFIERKEYS_FLAGS(keys & !(LEFT | RIGHT)));
        unsafe { self.target.Drop(&self.object, keys, at, &mut effect) }.unwrap();
        effect.0
    }
}
/// Press on a row and drag it. `hand` is what goes on until it is let go, and
/// returns what whoever took it says.
fn drag(name: &'static str, right: bool, hand: impl FnMut(HWND, &IDataObject) -> u32 + 'static) {
    let done = Rc::new(std::cell::Cell::new(false));
    let is_done = done.clone();
    let mut hand = hand;
    manager(|m| {
        let hand = move |hwnd: HWND, object: &IDataObject| {
            let effect = hand(hwnd, object);
            is_done.set(true);
            effect
        };
        m.moving.as_mut().unwrap().drags.hand = Some(Box::new(hand))
    });
    let button = if right { Button::Right } else { Button::Left };
    act(|f| {
        let folder = f.pane().folder.as_ref().unwrap();
        let is = |i: &u32| folder.list.shown(*i as usize) == name;
        let row = folder.rows.iter().position(is).unwrap();
        let place = f.place(f.at_pane(), row);
        let at = (place.x + 60., place.mid());
        f.down(button, at, 1, PLAIN);
        f.moved((at.0 + 12., at.1), PLAIN)
    });
    assert!(until(5000, |_| done.get()), "nothing was dragged");
}
/// From one place of the first window to another, with these keys.
pub fn drag_to(name: &'static str, to: At, keys: u32) {
    let right = keys & RIGHT != 0;
    drag(name, right, move |_, object| {
        let held = Held::new(object, 0);
        held.comes(At::Row(name), keys);
        held.goes_on(to, keys);
        let done = held.lands(to, keys);
        assert_eq!(done, NONE, "nothing is left to do for the source");
        done
    })
}
fn comes(is: impl FnMut(&mut Manager) -> bool) {
    let there = until(12_000, is);
    assert!(there, "{}", manager(how_it_is).unwrap())
}

#[test]
fn a_file_goes_into_the_folder_it_is_let_go_over() {
    dragging(|| {
        let room = Room::new("dragged");
        for name in ["a.txt", "b.txt", "Deep/x.txt"] {
            room.file(&format!("here/{name}"), name);
        }
        open_in(&room, "here");
        choose(&["a.txt"]);
        drag_to("a.txt", At::Row("Deep"), LEFT);
        comes(|m| shown(m).0 == ["Deep", "b.txt"] && no_jobs(m));
        assert_eq!(room.names("here/Deep"), ["a.txt", "x.txt"]);
        // On one drive it is moved, and to where it is already it is not.
        drag_to("b.txt", At::Blank, LEFT);
        settle(200);
        assert_eq!(room.names("here"), ["Deep", "b.txt"]);
        // Into itself no folder goes, and nobody is told of a trouble.
        drag_to("Deep", At::Row("Deep"), LEFT);
        settle(200);
        assert!(manager(no_jobs).unwrap() && room.at("here/Deep/a.txt").exists());
        assert!(!manager(|m| m.windows[0].files.is_dragged_over()).unwrap());
        // Ctrl copies, beside itself with a number.
        drag_to("b.txt", At::Blank, LEFT | CTRL_KEY);
        comes(|m| chosen(m) == ["b (2).txt"]);
        // And over the name of the bin it is thrown away.
        drag_to("b (2).txt", At::Named("Recycle Bin"), LEFT);
        comes(|m| shown(m).0 == ["Deep", "b.txt"] && no_jobs(m));
        assert_eq!(room.in_bin(), [room.at("here/b (2).txt")]);
        leave();
        room.end()
    })
}

#[test]
#[ignore = "A measurement, for a release build"]
fn fifty_thousand_files_are_dragged() {
    use std::time::Instant;
    dragging(|| {
        let room = Room::new("many");
        let here = room.folder("here");
        room.folder("here/Deep");
        for i in 0..50_000 {
            std::fs::write(here.join(format!("{i:05}.txt")), "").unwrap()
        }
        open_in(&room, "here");
        assert!(until(20_000, |m| shown(m).0.len() == 50_001));
        key(Key::Letter('A'), CTRL);
        // The folder is none of them.
        act(|f| {
            let folder = f.pane_mut().folder.as_mut().unwrap();
            let (list, first) = (folder.list.clone(), folder.rows[0]);
            folder.chosen.set(&list, first, false)
        });
        let begun = Instant::now();
        drag("00000.txt", false, move |_, object| {
            let began = begun.elapsed();
            let held = Held::new(object, 0);
            let first = Instant::now();
            assert_eq!(held.comes(At::Row("Deep"), LEFT), MOVE);
            let first = first.elapsed();
            let on = Instant::now();
            for _ in 0..100 {
                held.goes_on(At::Row("Deep"), LEFT);
            }
            let on = on.elapsed() / 100;
            println!("Begun after {began:?}, over the window after {first:?}, on in {on:?}");
            unsafe { held.target.DragLeave() }.unwrap();
            NONE
        });
        leave();
        room.end()
    })
}

/// Alt makes a shortcut. It leads to the file, and Undo takes it away.
#[test]
fn a_shortcut_is_made_with_alt() {
    dragging(|| {
        let room = Room::new("link");
        let a = room.file("here/a.txt", "a");
        room.folder("here/Deep");
        open_in(&room, "here");
        for _ in 0..2 {
            drag_to("a.txt", At::Blank, LEFT | ALT_KEY);
            comes(|m| no_jobs(m) && chosen(m).len() == 1 && chosen(m)[0].contains("Shortcut"));
        }
        let names = room.names("here");
        assert_eq!(
            names,
            [
                "Deep",
                "a.txt",
                "a.txt - Shortcut (2).lnk",
                "a.txt - Shortcut.lnk"
            ]
        );
        let link = room.at("here").join("a.txt - Shortcut.lnk");
        let bytes = std::fs::read(link).unwrap();
        let name: Vec<u8> = a.file_name().unwrap().to_string_lossy().bytes().collect();
        assert!(bytes.windows(name.len()).any(|w| w == name));
        key(Key::Letter('Z'), CTRL);
        comes(|m| shown(m).0.len() == 3);
        assert_eq!(room.names("here").len(), 3);
        assert!(room.in_bin().is_empty(), "it goes back where it was made");
        leave();
        room.end()
    })
}

/// The file was moved nowhere, and nobody must think so.
#[test]
fn a_shortcut_is_said_to_be_created() {
    dragging(|| {
        let room = Room::new("linksaid");
        for name in ["a.txt", "b.txt"] {
            room.file(&format!("here/{name}"), name);
        }
        room.folder("here/Deep");
        open_in(&room, "here");
        let mut said = vec![];
        for (names, count) in [(&["a.txt"][..], 1), (&["a.txt", "b.txt"], 3)] {
            choose(names);
            drag_to("a.txt", At::Row("Deep"), LEFT | ALT_KEY);
            comes(|m| no_jobs(m) && room.names("here/Deep").len() == count);
            comes(|m| line_of(m).is_some());
            said.push(manager(line_of).flatten().unwrap())
        }
        leave();
        room.end();
        assert_eq!(said, ["Shortcut created", "2 shortcuts created"]);
    })
}

/// The right button asks, and what is chosen is done. Escape does nothing.
#[test]
fn the_right_button_asks_what_to_do() {
    dragging(|| {
        let room = Room::new("asks");
        room.file("here/a.txt", "a");
        room.folder("here/Deep");
        open_in(&room, "here");
        let rows = |m: &mut Manager| -> Vec<String> {
            let open = m.menus.open.as_ref();
            open.map_or(vec![], |o| {
                o.menu.rows.iter().map(|r| r.name.to_string()).collect()
            })
        };
        let press = |vk| {
            manager(|m| m.menu_event(frame::Event::Key(vk, false)));
        };
        drag_to("a.txt", At::Row("Deep"), RIGHT);
        comes(|m| m.menus.is_open());
        assert_eq!(
            manager(rows).unwrap(),
            ["Move here", "Copy here", "Create shortcuts here", "Cancel"]
        );
        press(windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE);
        settle(200);
        assert!(!manager(|m| m.menus.is_open()).unwrap());
        assert_eq!(room.names("here/Deep"), [""; 0]);
        drag_to("a.txt", At::Row("Deep"), RIGHT);
        comes(|m| m.menus.is_open());
        for _ in 0..2 {
            press(windows::Win32::UI::Input::KeyboardAndMouse::VK_DOWN)
        }
        press(windows::Win32::UI::Input::KeyboardAndMouse::VK_RETURN);
        comes(|m| no_jobs(m) && room.names("here/Deep") == ["a.txt"]);
        assert!(room.at("here/a.txt").exists(), "the second one copies");
        leave();
        room.end()
    })
}

/// A folder opens under the pointer after a while, although Windows has the
/// thread, and the drop goes into what is there then. Escape lets go.
#[test]
fn a_folder_opens_under_what_is_dragged() {
    dragging(|| {
        let room = Room::new("hover");
        room.file("here/a.txt", "a");
        room.file("here/Deep/x.txt", "x");
        open_in(&room, "here");
        drag("a.txt", false, |_, object| {
            let held = Held::new(object, 0);
            // The keys say what it will be, and they may change.
            let deep = At::Row("Deep");
            assert_eq!(held.comes(deep, LEFT | CTRL_KEY | SHIFT_KEY), LINK);
            assert_eq!(held.goes_on(deep, LEFT | CTRL_KEY), COPY);
            assert_eq!(held.goes_on(deep, LEFT | SHIFT_KEY), MOVE);
            assert_eq!(held.goes_on(deep, LEFT), MOVE);
            pump(400);
            assert_eq!(manager(|m| shown(m).0.len()), Some(2), "not yet");
            pump(800);
            assert_eq!(manager(|m| shown(m).0), Some(vec!["x.txt".into()]));
            assert_eq!(held.goes_on(At::Blank, LEFT), MOVE);
            // Escape: the window hears that it went, and nothing else.
            unsafe { held.target.DragLeave() }.unwrap();
            NONE
        });
        settle(200);
        assert!(!manager(|m| m.windows[0].files.is_dragged_over()).unwrap());
        assert!(manager(no_jobs).unwrap() && room.at("here/a.txt").exists());
        leave();
        room.end()
    })
}

/// Over another tab, and into another window.
#[test]
fn it_goes_to_a_tab_and_to_another_window() {
    dragging(|| {
        let room = Room::new("windows");
        for name in ["a", "b", "c"] {
            room.file(&format!("here/{name}.txt"), name);
        }
        room.folder("Tabbed");
        room.folder("other");
        open_in(&room, "here");
        act(|f| f.open_tab(&room.at("Tabbed"), true));
        comes(|m| m.windows[0].files.tabs.len() == 2);
        drag_to("a.txt", At::Named("Tabbed"), LEFT);
        comes(|m| no_jobs(m) && room.names("Tabbed") == ["a.txt"]);
        manager(|m| {
            m.ask(super::super::super::Ask::Folder(room.at("other")))
                .unwrap()
        });
        comes(|m| {
            m.windows.len() == 2
                && m.windows[1].waits.is_none()
                && m.windows[1].files.pane().folder.is_some()
        });
        drag("b.txt", false, |_, object| {
            let held = Held::new(object, 1);
            held.comes(At::Blank, LEFT);
            held.lands(At::Blank, LEFT)
        });
        comes(|m| no_jobs(m) && room.names("other") == ["b.txt"]);
        // It is chosen in the window it came to.
        comes(|m| {
            let f = m.windows[1].files.pane().folder.as_ref().unwrap();
            f.chosen.count() == 1
        });
        assert_eq!(room.names("here"), ["c.txt"]);
        leave();
        room.end()
    })
}

/// Another program took them. They go to the bin only when both of its words
/// say that it has moved them and left the rest to us.
#[test]
fn what_another_program_took_is_removed_only_on_both_its_words() {
    fn say(object: &IDataObject, effect: u32) {
        super::apart::set(object, "Performed DropEffect", effect)
    }
    dragging(|| {
        let room = Room::new("words");
        for name in ["a", "b", "c", "d", "e"] {
            room.file(&format!("here/{name}.txt"), name);
        }
        open_in(&room, "here");
        // It has only copied it, it has moved it itself, and it says one word
        // without the other.
        drag("a.txt", false, |_, _| COPY);
        drag("a.txt", false, |_, object| {
            say(object, NONE);
            MOVE
        });
        drag("a.txt", false, |_, object| {
            say(object, MOVE);
            NONE
        });
        settle(400);
        assert_eq!(room.names("here").len(), 5);
        drag("b.txt", false, |_, object| {
            say(object, MOVE);
            MOVE
        });
        comes(|m| no_jobs(m) && shown(m).0.len() == 4);
        assert_eq!(room.in_bin(), [room.at("here/b.txt")]);
        // One that goes on reading after the drop. Until it is done nothing is
        // removed, whatever its first word was.
        let later = Rc::new(RefCell::new(None));
        let keeps = later.clone();
        drag("c.txt", false, move |_, object| {
            let read: IDataObjectAsyncCapability = windows::core::Interface::cast(object).unwrap();
            unsafe {
                assert!(read.GetAsyncMode().unwrap().as_bool());
                read.StartOperation(None).unwrap()
            }
            keeps.replace(Some((object.clone(), read)));
            MOVE
        });
        settle(400);
        assert_eq!(room.names("here").len(), 4);
        let (object, read) = later.take().unwrap();
        say(&object, MOVE);
        unsafe { read.EndOperation(S_OK, None, MOVE).unwrap() };
        comes(|m| no_jobs(m) && shown(m).0 == ["a.txt", "d.txt", "e.txt"]);
        // And one that failed.
        let keeps = later.clone();
        drag("d.txt", false, move |_, object| {
            let read: IDataObjectAsyncCapability = windows::core::Interface::cast(object).unwrap();
            unsafe { read.StartOperation(None).unwrap() };
            say(object, MOVE);
            keeps.replace(Some((object.clone(), read)));
            MOVE
        });
        let (_object, read) = later.take().unwrap();
        unsafe { read.EndOperation(E_FAIL, None, MOVE).unwrap() };
        settle(400);
        assert_eq!(room.names("here"), ["a.txt", "d.txt", "e.txt"]);
        leave();
        room.end()
    })
}

/// It has read them to the end while the drag still lasts, and says that it
/// has moved them. Then the drag itself ends with nothing done.
#[test]
fn a_drag_that_ends_with_nothing_removes_nothing_whatever_was_read() {
    dragging(|| {
        let room = Room::new("bothwords");
        for name in ["a.txt", "b.txt", "c.txt"] {
            room.file(&format!("here/{name}"), name);
        }
        open_in(&room, "here");
        for (name, returned) in [("a.txt", NONE), ("b.txt", MOVE)] {
            drag(name, false, move |_, object| {
                let read: IDataObjectAsyncCapability =
                    windows::core::Interface::cast(object).unwrap();
                unsafe { read.StartOperation(None).unwrap() };
                super::apart::set(object, "Performed DropEffect", MOVE);
                unsafe { read.EndOperation(S_OK, None, MOVE).unwrap() };
                pump(300);
                returned
            });
            settle(400);
            comes(no_jobs)
        }
        let (here, binned) = (room.names("here"), room.in_bin());
        leave();
        room.end();
        assert_eq!(here, ["a.txt", "c.txt"]);
        assert_eq!(binned, [room.at("here/b.txt")]);
    })
}

/// The other program has taken the file, and both words are true of it.
/// Before it answers, somebody else has saved a new file at the old name.
#[test]
fn a_reused_name_is_not_the_file_we_gave_away() {
    dragging(|| {
        let room = Room::new("reuse");
        let given = room.file("here/draft.txt", "first draft");
        let there = room.folder("there").join("draft.txt");
        open_in(&room, "here");
        drag("draft.txt", false, move |_, object| {
            std::fs::rename(&given, &there).unwrap();
            std::fs::write(&given, "second draft").unwrap();
            super::apart::set(object, "Performed DropEffect", MOVE);
            MOVE
        });
        settle(400);
        comes(no_jobs);
        let arrived = room.read("there/draft.txt");
        let here = std::fs::read_to_string(room.at("here/draft.txt")).ok();
        let binned: Vec<_> = room
            .binned()
            .iter()
            .map(|b| std::fs::read_to_string(&b.place).unwrap())
            .collect();
        leave();
        room.end();
        assert_eq!(arrived, "first draft");
        assert_eq!(here.as_deref(), Some("second draft"), "in bin: {binned:?}");
    })
}

/// A sender that cleans up after COPY must not hear it for a list of which
/// only the first name could be used. Nothing opens the relative path.
#[test]
fn a_partial_list_is_not_a_whole_drop() {
    use platform_win::exchange::{give, list_of};
    dragging(|| {
        let room = Room::new("partial");
        let first = room.file("temp/one.txt", "one");
        room.file("here/x.txt", "x");
        open_in(&room, "here");
        let list = list_of(&[first, "two.txt".into()]);
        let object = give(list, Some(COPY), |_| {});
        let held = Held::new(&object, 0);
        let keys = LEFT | CTRL_KEY;
        let shown = held.comes(At::Blank, keys);
        let said = held.lands(At::Blank, keys);
        comes(no_jobs);
        let names = room.names("here");
        drop(held);
        leave();
        room.end();
        assert!(shown == COPY || shown == NONE);
        assert_eq!(said, NONE, "what arrived: {names:?}");
    })
}

/// The program did not stop anywhere. It has named a file in a way that leads
/// nowhere, and that is what the line says.
#[test]
fn a_list_with_a_bad_name_is_told_as_what_it_is() {
    use platform_win::exchange::{give, list_of};
    dragging(|| {
        let room = Room::new("badname");
        let first = room.file("temp/one.txt", "one");
        room.file("here/x.txt", "x");
        open_in(&room, "here");
        let object = give(list_of(&[first, "two.txt".into()]), Some(COPY), |_| {});
        let held = Held::new(&object, 0);
        held.comes(At::Blank, LEFT);
        assert_eq!(held.lands(At::Blank, LEFT), NONE);
        comes(says("Close"));
        let line = manager(line_of).flatten().unwrap();
        drop(held);
        leave();
        room.end();
        assert_eq!(
            line,
            "Nothing was copied. The other app didn’t say where all of its files are"
        );
    })
}

/// The final DragOver described a copy. Ctrl comes up with the button,
/// without another DragOver that would have shown the person a move.
#[test]
fn a_drop_does_not_upgrade_the_last_copy_label_to_a_move() {
    use platform_win::exchange::{give, list_of};
    dragging(|| {
        let room = Room::new("label");
        let file = room.file("temp/x.txt", "original");
        room.file("here/y.txt", "y");
        open_in(&room, "here");
        let object = give(list_of(std::slice::from_ref(&file)), Some(COPY), |_| {});
        let held = Held::new(&object, 0);
        assert_eq!(held.comes(At::Blank, LEFT | CTRL_KEY), COPY);
        let said = held.lands(At::Blank, LEFT);
        comes(no_jobs);
        let stayed = file.exists();
        let names = room.names("here");
        drop(held);
        leave();
        room.end();
        assert!(stayed, "sender heard {said}, destination: {names:?}");
    })
}
