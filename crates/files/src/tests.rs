//! A window without a window: folders are handed to it, keys and the pointer
//! are told to it, and what it wants done is read back.
use super::*;
use crate::folder::tests::loaded;
use platform_win::listing::{Called, Drive, DriveKind, Home, Typed, Used};
pub(crate) mod below;
mod choices;
mod groups;
mod icons;
mod made;
mod preview;
mod reached;
mod rename;

pub(crate) const NONE: Mods = Mods {
    ctrl: false,
    shift: false,
    alt: false,
};
pub(crate) const CTRL: Mods = Mods { ctrl: true, ..NONE };
pub(crate) const SHIFT: Mods = Mods {
    shift: true,
    ..NONE
};
const ALT: Mods = Mods { alt: true, ..NONE };
/// Files as a folder of the test's holds them: name, size, time, attributes.
type File<'a> = (&'a str, u64, i64, u32);

pub(crate) struct Stage {
    pub f: Files,
}
impl Stage {
    pub fn new() -> Self {
        let (renderer, _) = render::headless(8, 8).unwrap();
        let shared = Shared {
            pins: vec![
                Pin {
                    home: Some(Home::Desktop),
                    path: r"C:\Users\one\Desktop".into(),
                },
                Pin {
                    home: Some(Home::Downloads),
                    path: r"C:\Users\one\Downloads".into(),
                },
            ],
            profile: Some(r"C:\Users\one".into()),
            drives: vec![Drive {
                root: r"C:\".into(),
                letter: 'C',
                label: "System".into(),
                kind: DriveKind::Fixed,
                room: Some((1 << 37, 1 << 39)),
                comes_out: false,
            }],
            ..Default::default()
        };
        let mut f = Files::new(Rc::new(RefCell::new(shared)), Rc::new(renderer));
        f.now = 100.;
        f.lay();
        Self { f }
    }
    /// Answer the folder the window waits for.
    pub fn answer(&mut self, files: &[File]) -> PathBuf {
        let mut path = None;
        for want in self.f.wants() {
            if let Want::Read {
                ticket,
                path: p,
                sort,
                ..
            } = want
            {
                let mut l = loaded(files, sort);
                l.path = p.clone();
                assert!(self.f.loaded(ticket, Ok(l)));
                path = Some(p)
            }
        }
        self.f.lay();
        path.expect("a folder was asked for")
    }
    /// The same for the bin: files by where they were.
    pub fn answer_bin(&mut self, files: &[File]) {
        let wants = self.f.wants().into_iter();
        let mut reads = wants.filter_map(|w| match w {
            Want::Read { ticket, sort, .. } => Some((ticket, sort)),
            _ => None,
        });
        let (ticket, sort) = reads.next().expect("the bin was asked for");
        let list = Listing::sample_bin(files.iter().copied());
        let names = platform_win::listing::by_name(&list);
        let order = platform_win::listing::arranged(&list, &names, sort, &[]);
        let l = Loaded {
            path: Place::Bin.path(),
            list: Arc::new(list),
            names: Arc::new(names),
            order: Arc::new(order),
            groups: None,
            sort,
            at: None,
            free: None,
        };
        assert!(self.f.loaded(ticket, Ok(l)));
        self.f.lay()
    }
    pub fn show(&mut self, path: &str, files: &[File]) {
        self.f.show(Path::new(path), vec![]);
        self.answer(files);
    }
    pub fn names(&self) -> Vec<String> {
        let f = self.f.pane().folder.as_ref().unwrap();
        let name = |i: &u32| f.list.shown(*i as usize).into_owned();
        f.rows.iter().map(name).collect()
    }
    pub fn chosen(&self) -> Vec<String> {
        let f = self.f.pane().folder.as_ref().unwrap();
        let name = |i: u32| f.list.shown(i as usize).into_owned();
        f.picked().into_iter().map(name).collect()
    }
    pub fn key(&mut self, key: Key, m: Mods) {
        self.f.key(key, m, false);
        self.f.lay()
    }
    pub fn text(&mut self, text: &str) {
        for c in text.chars() {
            self.f.letter(c)
        }
        self.f.lay()
    }
    pub fn middle(&self, spot: Spot) -> (f32, f32) {
        let at = self
            .f
            .control(spot)
            .unwrap_or_else(|| panic!("{spot:?}"))
            .at;
        (at.x + at.w / 2., at.mid())
    }
    pub fn click(&mut self, at: (f32, f32), m: Mods) {
        self.f.down(Button::Left, at, 1, m);
        self.f.up(Button::Left, at, m);
        self.f.lay()
    }
    pub fn press(&mut self, spot: Spot) {
        let at = self.middle(spot);
        self.click(at, NONE)
    }
    /// The name of a row, or the empty part beside it.
    pub fn row(&self, row: usize, beside: bool) -> (f32, f32) {
        let l = &self.f.layout.panes[self.f.at_pane()];
        if let Some(t) = l.tiles.get(row - l.rows.start) {
            let x = if beside {
                t.at.x + 1.
            } else {
                t.at.x + t.at.w / 2.
            };
            return (x, t.picture.mid());
        }
        let y = self.f.place(self.f.at_pane(), row).y + 10.;
        let end = l.names[row - l.rows.start];
        (if beside { end + 30. } else { end - 4. }, y)
    }
}
const FEW: [File; 5] = [
    ("Folder", 0, 5, 0x10),
    ("a.txt", 10, 4, 0),
    ("b.txt", 30, 3, 0),
    ("c.png", 20, 2, 0),
    (".hidden", 1, 1, 2),
];
fn many(n: usize) -> Vec<String> {
    (0..n).map(|i| format!("file {i:05}.txt")).collect()
}
fn of(names: &[String]) -> Vec<File<'_>> {
    names.iter().map(|n| (n.as_str(), 1, 1, 0)).collect()
}

/// Another program points at files in a folder that is open here already.
#[test]
fn files_are_pointed_out_where_their_folder_is_open() {
    let names = many(500);
    let mut s = Stage::new();
    s.show(r"C:\work", &of(&names));
    s.f.open_tab(Path::new(r"C:\Else"), false);
    s.answer(&FEW);
    let work = Path::new(r"c:\WORK\");
    assert_eq!(s.f.shows(Path::new(r"C:\else")), Some(true));
    assert_eq!(s.f.shows(work), Some(false));
    assert_eq!(s.f.shows(Path::new(r"C:\")), None);
    assert!(!s.f.turn_to(Path::new(r"C:\")));
    // In another tab, and far below what is in sight.
    let point = |s: &mut Stage, names: &[&str]| {
        let names = names.iter().map(Into::into).collect();
        assert!(s.f.point_out(work, names));
        s.f.lay()
    };
    point(&mut s, &["FILE 00300.TXT", "file 00301.txt"]);
    assert_eq!((s.f.tab, s.f.wants().len()), (0, 0));
    assert_eq!(s.chosen(), ["file 00300.txt", "file 00301.txt"]);
    assert!(s.f.layout.panes[0].rows.contains(&300));
    // A filter that hides it goes. One that does not stays.
    s.f.part = Part::Filter;
    s.text("0010");
    point(&mut s, &["file 00105.txt"]);
    assert_eq!((s.names().len(), s.chosen().len()), (11, 1));
    s.f.part = Part::Filter;
    point(&mut s, &["file 00400.txt"]);
    assert_eq!(s.chosen(), ["file 00400.txt"]);
    assert_eq!((s.names().len(), s.f.part), (500, Part::List));
    // One that was made a moment ago is not known yet.
    point(&mut s, &["new.txt"]);
    let mut more = of(&names);
    more.push(("new.txt", 1, 1, 0));
    // Two more are pointed at before the folder is there. The last word wins.
    point(&mut s, &["file 00001.txt"]);
    point(&mut s, &["new.txt"]);
    assert_eq!(s.answer(&more), Path::new(r"C:\work"));
    assert_eq!(s.chosen(), ["new.txt"]);
    assert!(s.f.layout.panes[0].rows.contains(&500));
    assert!(s.f.pane().back.is_empty())
}
#[test]
fn pointing_at_a_hidden_file_cannot_open_it_with_enter() {
    let mut s = Stage::new();
    let work = Path::new(r"C:\work");
    s.f.show(work, vec![".hidden".into()]);
    s.answer(&FEW);
    assert!(s.chosen().is_empty());
    assert_eq!(s.f.pane().folder.as_ref().unwrap().cursor, None);
    s.key(Key::Enter, NONE);
    assert!(s.f.wants().is_empty());

    // A visible file in the same request still gets the keyboard.
    s.f.show(work, vec![".hidden".into(), "b.txt".into()]);
    s.answer(&FEW);
    assert_eq!(s.chosen(), ["b.txt"]);
    assert_eq!(s.f.pane().folder.as_ref().unwrap().cursor_row(), Some(2));
}
#[test]
fn a_day_with_the_keyboard() {
    let mut s = Stage::new();
    s.show(r"C:\work", &FEW);
    assert_eq!(s.names(), ["Folder", "a.txt", "b.txt", "c.png"]);
    s.key(Key::Down, NONE);
    s.key(Key::Down, NONE);
    s.key(Key::Down, SHIFT);
    assert_eq!(s.chosen(), ["a.txt", "b.txt"]);
    s.key(Key::Home, NONE);
    s.key(Key::Enter, NONE);
    assert_eq!(s.answer(&[]), Path::new(r"C:\work\Folder"));
    assert_eq!(s.f.state(0).unwrap().step, words::GO_UP);
    // Up again, with the folder one comes from under the keyboard.
    s.key(Key::Up, ALT);
    assert_eq!(s.answer(&FEW), Path::new(r"C:\work"));
    assert_eq!(s.chosen(), ["Folder"]);
    s.key(Key::Backspace, NONE);
    assert_eq!(s.answer(&[]), Path::new(r"C:\work\Folder"));
    s.key(Key::Right, ALT);
    s.answer(&FEW);
    // Hidden files come and go. The rest stays as it is.
    s.key(Key::Letter('H'), CTRL);
    assert_eq!(s.names().len(), 5);
    assert_eq!(s.chosen(), ["Folder"]);
    s.key(Key::Letter('A'), CTRL);
    assert_eq!(s.chosen().len(), 5);
    s.key(Key::Escape, NONE);
    assert!(s.chosen().is_empty());
    s.text("c");
    assert_eq!(s.chosen(), ["c.png"]);
    s.key(Key::Enter, NONE);
    let wants = s.f.wants();
    let file = PathBuf::from(r"C:\work\c.png");
    assert!(matches!(&wants[..], [.., Want::Open(files)] if files[..] == [file]));
    s.key(
        Key::Letter('C'),
        Mods {
            shift: true,
            ..CTRL
        },
    );
    assert!(matches!(&s.f.wants()[..], [Want::Copy(t)] if t == "\"C:\\work\\c.png\""))
}
#[test]
fn a_saved_filter_replaces_just_the_active_filter_and_keeps_its_number() {
    let mut s = Stage::new();
    s.show(r"C:\work", &FEW);
    s.f.shared.borrow_mut().saved_filters = vec![String::new(), "ext:txt".into()];
    let alt = Mods { alt: true, ..NONE };
    s.key(Key::Letter('2'), alt);
    assert_eq!(s.names().len(), 4);
    s.key(Key::Letter('F'), CTRL);
    s.text("temp");
    s.key(Key::Letter('1'), alt);
    assert_eq!(s.f.pane().filter.text, "temp");
    s.key(Key::Letter('2'), alt);
    assert_eq!(s.names(), ["a.txt", "b.txt"]);
    assert_eq!(s.f.pane().filter.text, "ext:txt");
    s.text(" b");
    assert_eq!(s.names(), ["b.txt"]);
    assert_eq!(s.f.shared.borrow().saved_filters[1], "ext:txt");
    s.key(Key::Letter('F'), CTRL);
    assert!(s
        .f
        .wants()
        .iter()
        .any(|w| matches!(w, Want::Below {text, ..} if text == "ext:txt b")));
}

#[test]
fn a_filter_is_typed_and_left_again() {
    let mut s = Stage::new();
    s.show(r"C:\work", &FEW);
    s.key(Key::Letter('F'), CTRL);
    s.text("txt");
    assert_eq!(s.names(), ["a.txt", "b.txt"]);
    assert_eq!(s.f.status().0, "2 of 4 shown");
    // Ctrl+A marks the text, and the first way down leads to the files.
    s.key(Key::Letter('A'), CTRL);
    assert!(s.chosen().is_empty());
    s.key(Key::Down, NONE);
    assert_eq!(s.chosen(), ["a.txt"]);
    s.key(Key::Escape, NONE);
    assert_eq!((s.names().len(), s.chosen().len()), (4, 1));
    s.key(Key::Letter('F'), CTRL);
    s.text("nothing has this");
    // What the list offers then is told in `tests/below.rs`.
    assert_eq!(s.f.state(0).unwrap().step, words::LOOK_BELOW);
    s.press(Spot::ClearFilter(0));
    assert_eq!(s.names().len(), 4)
}
#[test]
fn the_path_is_written_and_followed() {
    let mut s = Stage::new();
    s.show(r"C:\Users\one\Projects\Sable", &FEW);
    let crumbs = |s: &Stage| -> Vec<String> {
        let all = &s.f.layout.panes[0].crumbs;
        all.iter().map(|c| c.name.clone()).collect()
    };
    assert_eq!(crumbs(&s), ["one", "Projects", "Sable"]);
    s.key(Key::Letter('L'), CTRL);
    let a = s.f.address.as_ref().unwrap();
    assert_eq!(a.field.chosen(), r"C:\Users\one\Projects\Sable");
    s.text("desk");
    let Some(Want::Complete { ticket, text, .. }) = s.f.wants().pop() else {
        panic!("nothing was looked up")
    };
    assert_eq!(text, "desk");
    s.f.completed(ticket, vec!["desk lamp".into()]);
    s.f.completed(ticket - 1, vec!["an older answer".into()]);
    let a = s.f.address.as_ref().unwrap();
    assert_eq!(a.choices.len(), 2);
    s.key(Key::Down, NONE);
    s.key(Key::Enter, NONE);
    let Some(Want::Follow { ticket, text, .. }) = s.f.wants().pop() else {
        panic!("the place was not followed")
    };
    assert_eq!(text, r"C:\Users\one\Desktop");
    s.f.followed(ticket, Typed::Folder(text.into()));
    assert_eq!(s.answer(&FEW), Path::new(r"C:\Users\one\Desktop"));
    assert!(s.f.address.is_none());
    // What is not there keeps the text and offers what is.
    s.key(Key::Letter('L'), CTRL);
    s.text(r"C:\no\such");
    s.key(Key::Enter, NONE);
    let Some(Want::Follow { ticket, .. }) = s.f.wants().pop() else {
        panic!("the text was not followed")
    };
    s.f.followed(ticket, Typed::Trouble(Trouble::Gone(r"C:\".into())));
    s.f.lay();
    let a = s.f.address.as_ref().unwrap();
    assert_eq!(a.field.text, r"C:\no\such");
    assert_eq!(a.choices.len(), 1);
    s.key(Key::Escape, NONE);
    assert!(s.f.address.is_none());
    // A command.
    s.key(
        Key::Letter('P'),
        Mods {
            shift: true,
            ..CTRL
        },
    );
    s.text("two pan");
    s.key(Key::Enter, NONE);
    assert_eq!(s.f.panes().len(), 2);
    assert_eq!(s.answer(&FEW), Path::new(r"C:\Users\one\Desktop"))
}
/// Write this into the path and press Enter. The answer comes from outside.
fn follow(s: &mut Stage, text: &str, to: Typed) {
    s.key(Key::Letter('L'), CTRL);
    s.text(text);
    s.key(Key::Enter, NONE);
    let Some(Want::Follow { ticket, .. }) = s.f.wants().pop() else {
        panic!("{text} was not followed")
    };
    s.f.followed(ticket, to);
    s.f.lay()
}
fn nowhere(near: &str) -> Typed {
    Typed::Trouble(Trouble::Gone(near.into()))
}
/// A pinned folder and a drive are found by the name that stands at the side.
#[test]
fn a_place_is_found_by_the_name_it_has_here() {
    let mut s = Stage::new();
    s.show(r"C:\work", &FEW);
    for (text, path) in [
        ("downloads", r"C:\Users\one\Downloads"),
        ("  System (C:) ", r"C:\"),
        ("Desktop", r"C:\Users\one\Desktop"),
    ] {
        follow(&mut s, text, nowhere(r"C:\work"));
        assert_eq!(s.answer(&FEW), Path::new(path));
        assert!(s.f.address.is_none(), "{text}")
    }
    // By the name Windows has for it here, and by Sable's own.
    let german = Called::sample(&[(Home::Downloads, "Herunterladen")], "", "", "");
    s.f.shared.borrow_mut().called = german;
    for text in ["herunterladen", "Downloads"] {
        follow(&mut s, text, nowhere(r"C:\work"));
        assert_eq!(s.answer(&FEW), Path::new(r"C:\Users\one\Downloads"));
        s.show(r"C:\Users\one\Desktop", &FEW)
    }
    // What lies in the open folder comes first.
    let own = r"C:\Users\one\Desktop\Downloads";
    follow(&mut s, "Downloads", Typed::Folder(own.into()));
    assert_eq!(s.answer(&FEW), Path::new(own))
}
/// The name of a program starts it where the window is, and an address opens
/// in the browser. Only for whoever has written it and pressed Enter.
#[test]
fn a_program_and_a_page_start_for_whoever_writes_their_name() {
    let mut s = Stage::new();
    s.show(r"C:\work", &FEW);
    let program = |name: &str| Typed::Program(format!(r"C:\Windows\{name}.exe").into());
    let here = || PathBuf::from(r"C:\work");
    follow(&mut s, "notepad", program("notepad"));
    let wants = s.f.wants();
    let run =
        |w: &Want| matches!(w, Want::Run(p, at) if p.ends_with("notepad.exe") && *at == here());
    assert!(matches!(&wants[..], [w] if run(w)));
    assert!(s.f.address.is_none());
    // The terminal wants to be told where it is.
    follow(&mut s, "WT", program("WT"));
    let wants = s.f.wants();
    assert!(matches!(&wants[..], [Want::Start("wt", at)] if *at == here()));
    let page = "https://example.com";
    follow(&mut s, page, Typed::Page(page.into()));
    assert!(matches!(&s.f.wants()[..], [Want::Page(p)] if p == page));
    // Whoever goes on writing means something else.
    s.key(Key::Letter('L'), CTRL);
    s.text("notepad");
    s.key(Key::Enter, NONE);
    let Some(Want::Follow { ticket, .. }) = s.f.wants().pop() else {
        panic!("the name was not followed")
    };
    s.text("s of today");
    s.f.wants();
    s.f.followed(ticket, program("notepad"));
    assert!(s.f.wants().is_empty() && s.f.address.is_some());
    s.key(Key::Escape, NONE);
    // A folder of the list that is gone by then starts nothing, whatever it
    // was called.
    for to in [program("notepad"), Typed::Page(page.into())] {
        s.key(Key::Letter('L'), CTRL);
        s.text("no");
        let Some(Want::Complete { ticket, .. }) = s.f.wants().pop() else {
            panic!("nothing was looked up")
        };
        s.f.completed(ticket, vec!["notepad".into()]);
        s.key(Key::Down, NONE);
        s.key(Key::Enter, NONE);
        let Some(Want::Follow { ticket, .. }) = s.f.wants().pop() else {
            panic!("the folder was not followed")
        };
        s.f.followed(ticket, to);
        assert!(s.f.wants().is_empty());
        assert!(s.f.address.as_ref().unwrap().trouble.is_some());
        s.key(Key::Escape, NONE);
    }
}
/// A folder that Windows gives everyone is found by its name where nobody has
/// pinned it, and so is the Control Panel. Windows is asked where it is.
#[test]
fn what_everyone_has_is_found_without_a_pin() {
    let mut s = Stage::new();
    s.show(r"C:\work", &FEW);
    s.f.shared.borrow_mut().pins.clear();
    s.f.shared.borrow_mut().called = Called::sample(&[(Home::Desktop, "Schreibtisch")], "", "", "");
    let sent = |s: &mut Stage| match s.f.wants().pop() {
        Some(Want::Follow { ticket, text, .. }) => Some((ticket, text)),
        _ => None,
    };
    for (text, meant) in [
        ("Desktop", "shell:Desktop"),
        ("schreibtisch", "shell:Desktop"),
        ("documents ", "shell:Personal"),
        ("Control Panel", "control"),
    ] {
        s.key(Key::Letter('L'), CTRL);
        s.text(text);
        s.key(Key::Enter, NONE);
        let (ticket, _) = sent(&mut s).unwrap();
        s.f.followed(ticket, nowhere(r"C:\work"));
        let (ticket, asked) = sent(&mut s).expect(text);
        assert_eq!(asked, meant);
        // It is not there either. That is said once, of what was written.
        s.f.followed(ticket, nowhere(r"C:\work"));
        assert!(sent(&mut s).is_none());
        let state = s.f.address.as_ref().unwrap().trouble.as_ref().unwrap();
        assert_eq!(state.title, format!("{} wasn’t found", text.trim()));
        s.key(Key::Escape, NONE)
    }
    // It leads to the folder, and the other one starts its program.
    s.key(Key::Letter('L'), CTRL);
    for (text, to) in [
        ("Desktop", Typed::Folder(r"E:\Moved\Desktop".into())),
        ("control panel", Typed::Program(r"C:\control.exe".into())),
    ] {
        s.key(Key::Letter('L'), CTRL);
        s.text(text);
        s.key(Key::Enter, NONE);
        let (ticket, _) = sent(&mut s).unwrap();
        s.f.followed(ticket, nowhere(r"C:\work"));
        let (ticket, _) = sent(&mut s).expect(text);
        s.f.followed(ticket, to.clone());
        assert!(s.f.address.is_none(), "{text}");
        match to {
            Typed::Folder(path) => assert_eq!(s.answer(&FEW), path),
            _ => assert!(matches!(s.f.wants().pop(), Some(Want::Run(..)))),
        }
    }
}
/// A window may be sent to a folder that never was. Only what this pane has
/// shown is no longer there.
#[test]
fn a_folder_nobody_has_seen_is_not_found() {
    let mut s = Stage::new();
    let gone = |s: &mut Stage| {
        for want in s.f.wants() {
            if let Want::Read { ticket, .. } = want {
                s.f.loaded(ticket, Err(Trouble::Gone(r"C:\work".into())));
            }
        }
        s.f.lay();
        let state = s.f.state(s.f.at_pane()).unwrap();
        (state.title, state.more, state.step)
    };
    let said = |title: &str| {
        let more = "The nearest existing folder is work.".to_owned();
        (title.to_owned(), more, "Open it")
    };
    s.f.show(Path::new(r"C:\work\never"), vec![]);
    assert_eq!(gone(&mut s), said("never wasn’t found"));
    s.key(Key::F(5), NONE);
    assert_eq!(gone(&mut s), said("never wasn’t found"));
    // This one was in sight, and stays the one that was.
    s.show(r"C:\work\was", &FEW);
    for _ in 0..2 {
        s.key(Key::F(5), NONE);
        assert_eq!(gone(&mut s), said("was is no longer there"))
    }
}
/// Nobody knows whether something was ever there.
#[test]
fn what_is_not_there_is_not_found() {
    let mut s = Stage::new();
    s.show(r"C:\work", &FEW);
    let said = |s: &Stage| {
        let a = s.f.address.as_ref().unwrap();
        let state = a.trouble.as_ref().unwrap();
        let more = state.more.is_empty();
        (state.title.clone(), more, a.choices.len())
    };
    follow(&mut s, r"C:\no\such", nowhere(r"C:\"));
    assert_eq!(said(&s), ("such wasn’t found".into(), false, 1));
    s.key(Key::Escape, NONE);
    // The folder that is open is no help.
    follow(&mut s, "nothing", nowhere(r"C:\work"));
    assert_eq!(said(&s), ("nothing wasn’t found".into(), true, 0));
    s.key(Key::Escape, NONE);
    // One that was shown has been there.
    let state = words::trouble(&Trouble::Gone(r"C:\work".into()), "Folder");
    assert_eq!(state.title, "Folder is no longer there")
}
#[test]
fn tabs_open_move_close_and_come_back() {
    let mut s = Stage::new();
    s.show(r"C:\one", &FEW);
    s.key(Key::Letter('T'), CTRL);
    s.answer(&FEW);
    s.show(r"C:\two", &FEW);
    assert_eq!((s.f.tabs.len(), s.f.tab), (2, 1));
    assert_eq!((s.f.title(0), s.f.title(1)), ("one".into(), "two".into()));
    // The middle button opens a folder behind, one after another.
    s.key(Key::Letter('1'), CTRL);
    let at = s.row(0, false);
    for _ in 0..2 {
        s.f.down(Button::Middle, at, 1, NONE);
        s.f.up(Button::Middle, at, NONE);
    }
    s.f.lay();
    assert_eq!((s.f.tabs.len(), s.f.tab), (4, 0));
    assert_eq!(s.answer(&FEW), Path::new(r"C:\one\Folder"));
    s.key(Key::Tab, CTRL);
    assert_eq!(s.f.title(s.f.tab), "Folder");
    s.key(Key::Letter('9'), CTRL);
    assert_eq!(s.f.title(s.f.tab), "two");
    s.key(Key::Letter('W'), CTRL);
    assert_eq!((s.f.tabs.len(), s.f.tab), (3, 2));
    s.key(
        Key::Letter('T'),
        Mods {
            shift: true,
            ..CTRL
        },
    );
    assert_eq!(s.answer(&FEW), Path::new(r"C:\two"));
    // Drawn to the front, and then out of the window.
    let (from, to) = (s.middle(Spot::Tab(3)), s.middle(Spot::Tab(0)));
    s.f.down(Button::Left, from, 1, NONE);
    s.f.moved(to, NONE);
    s.f.up(Button::Left, to, NONE);
    s.f.lay();
    assert_eq!((s.f.title(0), s.f.tab), ("two".into(), 0));
    let at = s.middle(Spot::Tab(0));
    s.f.down(Button::Left, at, 1, NONE);
    s.f.moved((at.0, 300.), NONE);
    s.f.up(Button::Left, (at.0, 300.), NONE);
    let out = s.f.wants().into_iter().find_map(|w| match w {
        Want::Window(Whole::Out(tab, ..)) => Some(tab),
        _ => None,
    });
    assert_eq!(out.unwrap().panes[0].path, Path::new(r"C:\two"));
    assert_eq!(s.f.tabs.len(), 3)
}
#[test]
fn the_pointer_chooses_as_in_explorer() {
    let mut s = Stage::new();
    let names = many(200);
    s.show(r"C:\work", &of(&names));
    let row = |s: &Stage, r| s.row(r, false);
    s.click(row(&s, 1), NONE);
    s.click(row(&s, 3), CTRL);
    assert_eq!(s.chosen().len(), 2);
    // Pressed among them they stay, until it was only a click.
    let at = row(&s, 3);
    s.f.down(Button::Left, at, 1, NONE);
    assert_eq!(s.chosen().len(), 2);
    s.f.up(Button::Left, at, NONE);
    assert_eq!(s.chosen(), ["file 00003.txt"]);
    s.click(row(&s, 6), SHIFT);
    assert_eq!(s.chosen().len(), 4);
    // Beside the names a rectangle begins.
    let from = s.row(8, true);
    s.f.down(Button::Left, from, 1, NONE);
    s.f.moved((from.0 + 50., from.1 + 56.), NONE);
    assert_eq!(s.chosen().len(), 3);
    assert!(s.f.band().is_some());
    // Held below the window, it takes the rows along.
    s.f.moved((from.0, 900.), NONE);
    let top = |s: &Stage| s.f.pane().folder.as_ref().unwrap().top;
    for _ in 0..30 {
        s.f.lay();
        assert!(s.f.step(1. / 60.))
    }
    assert!(top(&s) > 500. && s.chosen().len() > 40);
    s.f.up(Button::Left, (from.0, 900.), NONE);
    s.f.lay();
    assert!(!s.f.step(1. / 60.) && s.f.band().is_none());
    // Twice opens.
    let first = s.f.layout.panes[0].rows.start + 2;
    let at = s.row(first, true);
    s.f.wants();
    s.f.down(Button::Left, at, 1, NONE);
    s.f.up(Button::Left, at, NONE);
    s.f.down(Button::Left, at, 2, NONE);
    assert!(matches!(&s.f.wants()[..], [Want::Open(f)] if f.len() == 1));
    // Right of a chosen one keeps the choice. Elsewhere it moves there.
    s.f.up(Button::Left, at, NONE);
    s.click(row(&s, first + 3), SHIFT);
    s.f.down(Button::Right, row(&s, first + 1), 1, NONE);
    s.f.up(Button::Right, row(&s, first + 1), NONE);
    assert_eq!(s.chosen().len(), 4);
    assert!(matches!(&s.f.wants()[..], [Want::Menu(..)]));
    s.f.down(Button::Right, row(&s, first + 9), 1, NONE);
    assert_eq!(s.chosen().len(), 1)
}
#[test]
fn a_long_list_is_scrolled_by_all_four_ways() {
    let mut s = Stage::new();
    let names = many(100_000);
    s.show(r"C:\many", &of(&names));
    let top = |s: &Stage| s.f.pane().folder.as_ref().unwrap().top;
    let most = 100_000. * 28. - s.f.layout.panes[0].list.h as f64;
    s.key(Key::End, NONE);
    assert_eq!(top(&s), most);
    s.key(Key::PageUp, NONE);
    s.key(Key::PageUp, NONE);
    let page = top(&s);
    assert!(page < most && page > most - 1200.);
    // The thumb, from the end to the middle.
    let t = s.f.layout.panes[0].thumb.unwrap();
    let list = s.f.layout.panes[0].list;
    let at = (t.x + 2., t.y + 4.);
    s.f.down(Button::Left, at, 1, NONE);
    s.f.moved((at.0, list.mid() - t.h / 2. + 4.), NONE);
    s.f.lay();
    assert!((top(&s) / most - 0.5).abs() < 0.02);
    s.f.up(Button::Left, at, NONE);
    // A touchpad, a pixel at a time, and a wheel by whole notches.
    let was = top(&s);
    s.f.pointer = Some((600., 400.));
    s.f.wheel(0.1, 3., NONE);
    assert_eq!(top(&s), was + 8.);
    s.f.wheel(1., 3., NONE);
    assert_eq!(top(&s), was + 8.);
    while s.f.step(1. / 144.) {}
    assert_eq!(top(&s), was + 92.);
    // Every row in sight has a place and a name.
    s.f.lay();
    let l = &s.f.layout.panes[0];
    assert_eq!(l.rows.len(), l.names.len());
    let covered = l.rows.len() as f32 * 28.;
    assert!(covered >= l.list.h && covered < l.list.h + 56.)
}
#[test]
fn columns_are_sorted_moved_sized_and_kept() {
    let mut s = Stage::new();
    s.show(r"C:\work", &FEW);
    s.press(Spot::Column(0, By::Size));
    assert_eq!(s.names(), ["Folder", "b.txt", "c.png", "a.txt"]);
    s.press(Spot::Column(0, By::Size));
    assert_eq!(s.names(), ["Folder", "a.txt", "c.png", "b.txt"]);
    let (from, to) = (
        s.middle(Spot::Column(0, By::Size)),
        s.middle(Spot::Column(0, By::Modified)),
    );
    s.f.down(Button::Left, from, 1, NONE);
    s.f.moved(to, NONE);
    assert_eq!(s.f.moving_column(), Some((0, By::Size, By::Modified)));
    s.f.up(Button::Left, to, NONE);
    s.f.lay();
    let order = |s: &Stage| -> Vec<By> {
        let columns = s.f.layout.panes[0].columns.iter();
        columns.map(|c| c.0).collect()
    };
    assert_eq!(order(&s), [By::Name, By::Size, By::Modified, By::Kind]);
    // Where there is no room for all, the names keep theirs.
    s.f.size.0 = 760.;
    s.f.lay();
    assert_eq!(order(&s), [By::Name, By::Size, By::Modified]);
    s.f.size.0 = 1180.;
    s.f.lay();
    // The line before a column behind the name moves its left side.
    let edge = s.middle(Spot::Edge(0, By::Size));
    s.f.down(Button::Left, edge, 1, NONE);
    s.f.moved((edge.0 - 40., edge.1), NONE);
    s.f.up(Button::Left, (edge.0 - 40., edge.1), NONE);
    s.f.lay();
    let width = |s: &Stage, by| {
        let l = &s.f.layout.panes[0];
        l.columns.iter().find(|c| c.0 == by).unwrap().2
    };
    assert_eq!(width(&s, By::Size), 128.);
    // The folders below look the same, and those beside it do not.
    s.show(r"C:\work\Folder", &FEW);
    assert_eq!(width(&s, By::Size), 128.);
    assert_eq!(s.names(), ["Folder", "a.txt", "c.png", "b.txt"]);
    s.show(r"C:\other", &FEW);
    assert_eq!(width(&s, By::Size), 88.);
    assert_eq!(s.names(), ["Folder", "a.txt", "b.txt", "c.png"])
}
/// What the open list says, and which line the keyboard is on.
fn listed(s: &Stage) -> (Vec<String>, Option<usize>) {
    let Some(a) = &s.f.address else {
        return (vec![], None);
    };
    let all = a.choices.iter().map(|c| s.f.choice_name(c));
    (all.collect(), a.at)
}
#[test]
fn columns_are_chosen_from_a_list_and_moved_by_keys() {
    let mut s = Stage::new();
    s.show(r"C:\work", &FEW);
    let order = |s: &Stage| -> Vec<By> {
        let columns = s.f.layout.panes[0].columns.iter();
        columns.map(|c| c.0).collect()
    };
    // The right button lists them where it was pressed.
    let at = s.middle(Spot::Column(0, By::Size));
    s.f.down(Button::Right, at, 1, NONE);
    assert!(s.f.address.is_none());
    s.f.up(Button::Right, at, NONE);
    s.f.lay();
    let all = ["Modified", "Type", "Size", "Fit columns"].map(String::from);
    assert_eq!(listed(&s), (all.to_vec(), None));
    let list = s.f.layout.choices.unwrap();
    assert!(list.right() <= s.f.size.0 && list.y > at.1);
    // It stays open, and what was chosen is seen at once.
    s.press(Spot::Choice(1));
    s.press(Spot::Choice(0));
    assert_eq!(order(&s), [By::Name, By::Size]);
    s.press(Spot::Choice(0));
    assert_eq!(order(&s), [By::Name, By::Modified, By::Size]);
    assert_eq!(s.f.column_state(By::Kind), (false, false));
    // One that has no room says so.
    s.press(Spot::Choice(1));
    s.f.size.0 = 760.;
    s.f.lay();
    assert_eq!(s.f.column_state(By::Kind), (true, false));
    s.f.size.0 = 1180.;
    s.f.lay();
    // A press on the files closes it, and does what it always does.
    s.click(s.row(2, false), NONE);
    assert!(s.f.address.is_none() && s.chosen() == ["b.txt"]);
    // By keys alone: to the header, and one column on.
    s.key(Key::F(6), SHIFT);
    s.key(Key::Right, NONE);
    assert_eq!(s.f.stop_at(), Some(Spot::Column(0, By::Modified)));
    s.key(Key::Right, CTRL);
    s.key(Key::Right, CTRL);
    s.key(Key::Right, CTRL);
    assert_eq!(order(&s), [By::Name, By::Kind, By::Size, By::Modified]);
    assert_eq!(s.f.stop_at(), Some(Spot::Column(0, By::Modified)));
    s.key(Key::Left, CTRL);
    assert_eq!(order(&s), [By::Name, By::Kind, By::Modified, By::Size]);
    let width = |s: &Stage| {
        let columns = &s.f.pane().columns.0;
        columns.iter().find(|c| c.by == By::Modified).unwrap().width
    };
    s.key(Key::Right, SHIFT);
    s.key(Key::Right, SHIFT);
    s.key(Key::Left, SHIFT);
    assert_eq!(width(&s), 156.);
    (0..90).for_each(|_| s.key(Key::Left, SHIFT));
    assert_eq!(width(&s), 48.);
    // The list, and back to the column it was opened from.
    s.key(Key::Down, NONE);
    let (all, at) = listed(&s);
    assert_eq!((&*all[0], at), ("Type", Some(0)));
    s.key(Key::Space, NONE);
    assert_eq!(order(&s), [By::Name, By::Modified, By::Size]);
    // A letter goes to the line it begins, and no key gets past the list.
    s.text("s");
    assert_eq!(listed(&s).1, Some(2));
    s.key(Key::PageDown, NONE);
    s.key(Key::End, NONE);
    s.key(Key::Enter, NONE);
    assert!(s.f.address.is_none() && width(&s) > 60. && s.chosen() == ["b.txt"]);
    s.key(Key::Down, NONE);
    s.key(Key::Escape, NONE);
    assert_eq!(s.f.part, Part::Header);
    // All of it is kept for the folders below.
    let columns = s.f.pane().columns.clone();
    s.show(r"C:\work\Folder", &FEW);
    assert_eq!(s.f.pane().columns, columns)
}
#[test]
fn the_arrows_list_where_they_lead() {
    let mut s = Stage::new();
    for folder in [r"C:\a", r"C:\a\b", r"C:\c", r"C:\d"] {
        s.show(folder, &FEW)
    }
    // Nothing is ahead yet, so there is no list there.
    let right = |s: &mut Stage, spot: Spot| {
        let at = s.middle(spot);
        s.f.down(Button::Right, at, 1, NONE);
        s.f.up(Button::Right, at, NONE);
        s.f.lay()
    };
    right(&mut s, Spot::Forward);
    assert!(s.f.address.is_none());
    right(&mut s, Spot::Back);
    let names = |all: &[&str]| all.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    assert_eq!(listed(&s), (names(&["c", "b", "a"]), None));
    assert_eq!(s.f.choices_name(), words::VISITS.0);
    // A second press closes it, and goes nowhere.
    s.press(Spot::Back);
    assert!(s.f.address.is_none() && s.f.wants().is_empty());
    // Held down, the arrow lists them after half a second and not before.
    let at = s.middle(Spot::Back);
    s.f.now = 10.;
    s.f.down(Button::Left, at, 1, NONE);
    assert_eq!(s.f.wake_at(), Some(10.5));
    s.f.now = 10.4;
    s.f.step(0.1);
    assert!(s.f.address.is_none());
    s.f.now = 10.5;
    s.f.step(0.1);
    s.f.lay();
    assert_eq!((listed(&s).0.len(), s.f.wake_at()), (3, None));
    // The button is let go on a line, and that is the one.
    let line = s.middle(Spot::Choice(1));
    s.f.moved(line, NONE);
    s.f.up(Button::Left, line, NONE);
    assert_eq!(s.answer(&FEW), Path::new(r"C:\a\b"));
    let way = |s: &Stage| (s.f.pane().back.len(), s.f.pane().forward.len());
    assert_eq!((way(&s), s.f.address.is_none()), ((1, 2), true));
    right(&mut s, Spot::Forward);
    assert_eq!(listed(&s).0, names(&["c", "d"]));
    s.key(Key::Escape, NONE);
    // Let go where it was pressed, it stays open.
    s.f.now = 20.;
    s.f.down(Button::Left, at, 1, NONE);
    s.f.now = 20.5;
    s.f.step(0.1);
    s.f.up(Button::Left, at, NONE);
    s.f.lay();
    assert_eq!(listed(&s).0, names(&["a"]));
    // The middle button opens a line in a tab behind.
    let line = s.middle(Spot::Choice(0));
    s.f.down(Button::Middle, line, 1, NONE);
    s.f.up(Button::Middle, line, NONE);
    s.answer(&FEW);
    assert_eq!((s.f.tabs.len(), s.f.tab, way(&s)), (2, 0, (1, 2)));
    // A short press goes back by one, as it always did.
    s.press(Spot::Back);
    assert_eq!(s.answer(&FEW), Path::new(r"C:\a"));
    // By keys: from the arrow down into its list, or by its command.
    s.key(Key::F(6), NONE);
    s.key(Key::F(6), NONE);
    s.key(Key::F(6), NONE);
    s.key(Key::Home, NONE);
    assert_eq!(s.f.stop_at(), Some(Spot::Forward));
    s.key(Key::Down, NONE);
    assert_eq!(listed(&s), (names(&["b", "c", "d"]), Some(0)));
    s.key(Key::Escape, NONE);
    assert_eq!((s.f.part, s.f.stop_at()), (Part::Bar, Some(Spot::Forward)));
    s.f.write_path(Some(">go back to a"));
    assert!(s.f.address.as_ref().unwrap().choices.is_empty());
    s.f.write_path(Some(">go forward to a"));
    s.key(Key::Enter, NONE);
    s.key(Key::End, NONE);
    s.key(Key::Enter, NONE);
    assert_eq!(s.answer(&FEW), Path::new(r"C:\d"));
    assert_eq!(way(&s), (3, 0));
    // Twice in a row, before the first folder is there.
    s.key(Key::Left, ALT);
    s.key(Key::Left, ALT);
    let last = s.f.wants().into_iter().rev().find_map(|w| match w {
        Want::Read { path, .. } => Some(path),
        _ => None,
    });
    assert_eq!(last.unwrap(), Path::new(r"C:\a\b"))
}
#[test]
fn many_files_are_opened_only_after_a_yes() {
    let mut s = Stage::new();
    let names = many(40);
    s.show(r"C:\work", &of(&names));
    s.key(Key::Letter('A'), CTRL);
    s.key(Key::Enter, NONE);
    assert!(s.f.wants().is_empty());
    assert!(s.f.status().0.starts_with("Open 40 items?"));
    assert!(!s.f.accepts_folder());
    s.key(Key::Escape, NONE);
    assert!(s.f.question().is_none() && s.chosen().len() == 40);
    assert!(s.f.accepts_folder());
    s.key(Key::Enter, NONE);
    s.key(Key::Enter, NONE);
    assert!(matches!(&s.f.wants()[..], [Want::Open(f)] if f.len() == 40))
}
#[test]
fn confirming_many_items_keeps_each_folder_in_its_own_tab() {
    let mut s = Stage::new();
    let root = Path::new(r"C:\work");
    let folders: Vec<_> = (0..=MANY).map(|i| format!("Folder {i:02}")).collect();
    let mut items: Vec<File<'_>> = folders.iter().map(|f| (f.as_str(), 0, 1, 0x10)).collect();
    items.push(("notes.txt", 1, 1, 0));
    s.show(r"C:\work", &items);
    s.key(Key::Letter('A'), CTRL);
    s.key(Key::Enter, NONE);
    assert!(s.f.question().is_some());
    assert_eq!(s.f.tabs.len(), 1);
    assert!(s.f.wants().is_empty());
    s.key(Key::Enter, NONE);
    assert_eq!(s.f.tab, 0);
    assert_eq!(s.f.pane().path, root);
    assert_eq!(s.f.tabs.len(), folders.len() + 1);
    // Only the document is handed to Windows. The tabs read on demand.
    assert!(
        matches!(&s.f.wants()[..], [Want::Open(paths)] if paths.as_slice() == [root.join("notes.txt")])
    );
    for (i, folder) in folders.iter().enumerate() {
        s.f.choose_tab(i + 1);
        assert_eq!(s.answer(&FEW), root.join(folder));
        assert!(s.f.pane().back.is_empty())
    }
}
/// What the page in sight has on it.
fn on_page(s: &Stage) -> Vec<&str> {
    let cells = &s.f.layout.panes[s.f.at_pane()].cells;
    cells.iter().map(|c| c.name.as_str()).collect()
}
fn chosen_cell(s: &Stage) -> Option<&str> {
    let pane = s.f.at_pane();
    let k = s.f.cell_on(pane)?;
    s.f.cell_at(pane, k).map(|c| c.name.as_str())
}
/// More places than one: a drive that comes out, and things used before.
pub(crate) fn furnish(s: &mut Stage) {
    let mut shared = s.f.shared.borrow_mut();
    shared.pins.push(Pin {
        home: None,
        path: r"C:\Work".into(),
    });
    let stick = Drive {
        root: r"E:\".into(),
        letter: 'E',
        label: "Stick".into(),
        kind: DriveKind::Removable,
        room: Some((1 << 30, 1 << 34)),
        comes_out: true,
    };
    shared.drives.push(stick);
    let used = |path: &str, folder| Used {
        path: path.into(),
        folder,
        time: 1,
    };
    shared.used = vec![
        used(r"C:\Work\plan.docx", false),
        used(r"C:\Work\Old", true),
        used(r"C:\Else\plum.txt", false),
    ];
    drop(shared);
    s.f.lay()
}
#[test]
fn home_and_this_pc_are_pages_that_are_there_at_once() {
    let mut s = Stage::new();
    furnish(&mut s);
    s.show(r"C:\work", &FEW);
    s.key(Key::Home, ALT);
    // Nothing is read. Windows is only asked what is new.
    assert!(matches!(&s.f.wants()[..], [Want::Look]));
    assert_eq!((s.f.title(0), s.f.pane().back.len()), ("Home".into(), 1));
    let all = [
        "Desktop",
        "Downloads",
        "Work",
        "System (C:)",
        "Stick (E:)",
        "plan.docx",
        "Old",
        "plum.txt",
    ];
    assert_eq!(on_page(&s), all);
    assert_eq!(s.f.status().0, "8 items");
    // The first key goes to what is first. Up and down go line by line.
    s.key(Key::Down, NONE);
    s.key(Key::Right, NONE);
    assert_eq!(chosen_cell(&s), Some("Downloads"));
    s.key(Key::Down, NONE);
    assert_eq!(chosen_cell(&s), Some("Stick (E:)"));
    assert_eq!(s.f.status().0, "1.00 GB free of 16.0 GB");
    s.key(Key::Down, NONE);
    s.key(Key::Down, NONE);
    assert_eq!(chosen_cell(&s), Some("Old"));
    // A word that is typed, and one letter again and again.
    s.f.now += 5.;
    s.text("plu");
    assert_eq!(chosen_cell(&s), Some("plum.txt"));
    s.f.now += 5.;
    s.text("p");
    s.text("p");
    assert_eq!(chosen_cell(&s), Some("plum.txt"));
    s.key(Key::Enter, NONE);
    let file = PathBuf::from(r"C:\Else\plum.txt");
    assert!(matches!(&s.f.wants()[..], [Want::Open(f)] if f[..] == [file]));
    // It is as it was when one comes back to it.
    s.key(Key::Up, NONE);
    s.key(Key::Enter, NONE);
    assert_eq!(s.answer(&FEW), Path::new(r"C:\Work\Old"));
    s.key(Key::Left, ALT);
    assert_eq!(chosen_cell(&s), Some("Old"));
    assert_eq!((s.f.pane().back.len(), s.f.pane().forward.len()), (1, 1));
    s.key(Key::Right, ALT);
    assert_eq!(s.answer(&FEW), Path::new(r"C:\Work\Old"));
    // A filter leaves some of it, or says that it leaves nothing.
    s.key(Key::Left, ALT);
    s.key(Key::Letter('F'), CTRL);
    s.text("wo");
    assert_eq!(on_page(&s), ["Work"]);
    s.text("nder");
    assert_eq!(s.f.state(0).unwrap().step, words::CLEAR_FILTER);
    s.press(Spot::Step(0));
    assert_eq!(on_page(&s).len(), 8);
    // What goes elsewhere while it is chosen is chosen no longer.
    s.text("Dow");
    s.f.shared.borrow_mut().pins.remove(1);
    s.f.lay();
    assert_eq!((chosen_cell(&s), on_page(&s).len()), (None, 7))
}
#[test]
fn up_from_a_drive_leads_to_this_pc() {
    let mut s = Stage::new();
    furnish(&mut s);
    s.show(r"E:\Photos", &FEW);
    s.press(Spot::Up);
    s.answer(&FEW);
    assert!(s.f.can(Deed::Up));
    s.press(Spot::Up);
    assert_eq!(s.f.title(0), "This PC");
    assert_eq!(on_page(&s), ["System (C:)", "Stick (E:)"]);
    assert_eq!(chosen_cell(&s), Some("Stick (E:)"));
    assert!(!s.f.can(Deed::Up));
    // The arrow behind its name lists the drives, without a question.
    s.f.wants();
    s.press(Spot::Inside(0, 0));
    assert_eq!(s.f.address.as_ref().unwrap().choices.len(), 2);
    assert!(s.f.wants().is_empty());
    s.key(Key::Escape, NONE);
    // The box says what the place is called, and takes that name.
    s.key(Key::Letter('L'), CTRL);
    assert_eq!(s.f.address.as_ref().unwrap().field.text, "This PC");
    s.text("recycle bin");
    s.key(Key::Enter, NONE);
    let bin = Place::Bin.path();
    assert!(
        matches!(s.f.wants().last(), Some(Want::Read { path, sort, .. })
            if *path == bin && sort.by == By::Modified && sort.down)
    );
    // Twice opens, once chooses, and Ctrl opens a tab behind.
    s.press(Spot::Place(1));
    s.f.wants();
    let at = s.middle(Spot::Cell(0, 1));
    s.click(at, NONE);
    assert_eq!(chosen_cell(&s), Some("Stick (E:)"));
    s.click(at, CTRL);
    assert_eq!((s.f.tabs.len(), s.f.tab), (2, 0));
    s.f.down(Button::Left, at, 2, NONE);
    s.f.up(Button::Left, at, NONE);
    s.answer(&FEW);
    assert_eq!(s.f.title(0), "Stick (E:)")
}
#[test]
fn a_drive_is_asked_to_go_once_and_what_was_on_it_leaves() {
    let mut s = Stage::new();
    furnish(&mut s);
    s.show(r"E:\Photos", &FEW);
    s.f.open_tab(Path::new(r"C:\Work"), false);
    s.answer(&FEW);
    // Only the one that comes out has the button.
    assert!(s.f.control(Spot::Eject(0)).is_none());
    s.press(Spot::Eject(1));
    s.press(Spot::Eject(1));
    let root = PathBuf::from(r"E:\");
    assert!(matches!(&s.f.wants()[..], [Want::Eject(r)] if *r == root));
    let held = Ejected::Held(vec!["Paint".into(), "Word".into()]);
    s.f.ejected("Stick (E:)", &held);
    let said = "Paint and Word are still using Stick (E:)";
    assert_eq!(s.f.status(), (said.into(), true));
    // It went. The tab behind that showed it is at This PC now.
    s.f.shared.borrow_mut().ejecting.clear();
    assert!(!s.f.drive_gone(&root));
    assert_eq!(
        (s.f.title(0), s.f.title(1)),
        ("This PC".into(), "Work".into())
    );
    // The same button on the page.
    s.f.choose_tab(0);
    s.f.lay();
    s.f.wants();
    s.press(Spot::Out(0, 1));
    assert!(matches!(&s.f.wants()[..], [Want::Eject(r)] if *r == root))
}
#[test]
fn the_bin_shows_where_things_were_and_opens_none_of_them() {
    let mut s = Stage::new();
    s.f.show(&Place::Bin.path(), vec![]);
    let bin = [
        (r"C:\Work\old plan.txt", 10, 30, 0),
        (r"C:\Else\Sketches", 0, 50, 0x10),
        (r"C:\Work\b.txt", 5, 40, 0),
    ];
    s.answer_bin(&bin);
    // What went last comes first, folders before files as everywhere.
    assert_eq!(s.names(), ["Sketches", "b.txt", "old plan.txt"]);
    let name = |s: &Stage, by| s.f.control(Spot::Column(0, by)).unwrap().name.clone();
    assert_eq!(name(&s, By::Modified), "Deleted");
    assert_eq!(name(&s, By::From), "Original location");
    s.press(Spot::Column(0, By::From));
    assert_eq!(s.names(), ["Sketches", "b.txt", "old plan.txt"]);
    s.click(s.row(1, false), NONE);
    s.key(Key::Enter, NONE);
    let wants = s.f.wants();
    assert!(!wants.iter().any(|w| matches!(w, Want::Open(_))));
    assert_eq!(s.f.status(), (words::RESTORE_FIRST.into(), true));
    // Its path is the one it had.
    s.f.act(Deed::CopyPath);
    let path = "\"C:\\Work\\b.txt\"";
    assert!(matches!(&s.f.wants()[..], [Want::Copy(t)] if t == path));
    // Nobody restores or empties anything until there is somebody who can.
    let find = |s: &mut Stage| {
        s.f.write_path(Some(">empty rec"));
        let n = s.f.address.as_ref().unwrap().choices.len();
        s.f.leave_address();
        n
    };
    s.f.act(Deed::Restore);
    s.f.act(Deed::EmptyBin);
    assert!(find(&mut s) == 0 && s.f.wants().is_empty());
    s.f.can.bin = true;
    assert_eq!(find(&mut s), 1);
    s.f.act(Deed::Restore);
    s.f.act(Deed::EmptyBin);
    use crate::menu::Change::{EmptyBin, Restore};
    assert!(
        matches!(&s.f.wants()[..], [Want::Change(Restore(b)), Want::Change(EmptyBin)]
        if b.len() == 1 && b[0].from == Path::new(r"C:\Work\b.txt"))
    );
    s.f.show(&Place::Bin.path(), vec![]);
    s.answer_bin(&[]);
    assert_eq!(s.f.state(0).unwrap().step, words::GO_HOME);
    s.press(Spot::Step(0));
    assert_eq!(s.f.title(0), "Home")
}
#[test]
fn a_page_scrolls_to_what_the_keyboard_is_on() {
    let mut s = Stage::new();
    furnish(&mut s);
    s.f.size = (560., 380.);
    s.f.act(Deed::Go(Place::Home));
    s.f.lay();
    let l = |s: &Stage| s.f.layout.panes[0].clone();
    assert!(l(&s).thumb.is_some());
    s.key(Key::End, NONE);
    let (page, last) = (l(&s), l(&s).cells.last().unwrap().at);
    assert!(last.foot() <= page.list.foot() && last.y > page.list.y);
    assert!(s.f.pane().top().unwrap() > 0.);
    s.key(Key::Home, NONE);
    // With the line over it.
    assert_eq!(s.f.pane().top(), Some(0.));
    s.f.pointer = Some((400., 300.));
    s.f.wheel(1., 3., NONE);
    while s.f.step(1. / 144.) {}
    assert_eq!(s.f.pane().top(), Some(84.));
    // Half of a tile at the edge can be pressed, and nothing moves for it.
    s.f.lay();
    let cut = l(&s)
        .cells
        .iter()
        .position(|c| c.at.y < page.list.y && c.at.foot() > page.list.y);
    if let Some(k) = cut {
        s.click(s.middle(Spot::Cell(0, k)), NONE);
        assert_eq!((s.f.cell_on(0), s.f.pane().top()), (Some(k), Some(84.)))
    }
}
#[test]
fn what_lies_in_a_window_never_lies_on_something_else() {
    lies_apart(false);
    lies_apart(true)
}
fn lies_apart(pages: bool) {
    let mut s = Stage::new();
    let names = many(50);
    if pages {
        furnish(&mut s);
        s.f.act(Deed::Go(Place::Home))
    } else {
        s.show(
            r"C:\Users\one\a\rather\long\way\down\to\where\the\files\are",
            &of(&names),
        )
    }
    for split in [false, true] {
        if split {
            s.f.act(Deed::Split);
            if !pages {
                s.answer(&of(&names));
            }
        }
        for tabs in 0..3 {
            for _ in 0..tabs * 12 {
                s.f.open_tab(Path::new(r"C:\x"), true)
            }
            for size in [(1180., 760.), (720., 480.), (480., 320.), (2560., 1400.)] {
                s.f.size = size;
                s.f.lay();
                let l = &s.f.layout;
                let over = |a: &Rect, b: &Rect| {
                    a.x < b.right() && b.x < a.right() && a.y < b.foot() && b.y < a.foot()
                };
                // These lie on others by their nature.
                let own = |s: &Spot| {
                    !matches!(
                        s,
                        Spot::CloseTab(_)
                            | Spot::ClearFilter(_)
                            | Spot::Below(_)
                            | Spot::Eject(_)
                            | Spot::Out(..)
                            | Spot::Crumb(..)
                            | Spot::Inside(..)
                            | Spot::Edge(..)
                    )
                };
                let all: Vec<_> = l.controls.iter().filter(|c| own(&c.spot)).collect();
                for (i, a) in all.iter().enumerate() {
                    let at = &a.at;
                    assert!(
                        at.x >= 0. && at.y >= 0. && at.right() <= size.0 + 0.1,
                        "{a:?} {size:?}"
                    );
                    for b in &all[i + 1..] {
                        assert!(
                            !over(at, &b.at),
                            "{:?} and {:?} at {size:?}",
                            a.spot,
                            b.spot
                        )
                    }
                }
            }
        }
    }
}
