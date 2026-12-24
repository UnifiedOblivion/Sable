//! A window without a window: folders are handed to it, keys and the pointer
//! are told to it, and what it wants done is read back.
use super::*;
use crate::folder::tests::loaded;
use platform_win::listing::{Drive, DriveKind, Home, Typed};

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
                    home: Home::Desktop,
                    path: r"C:\Users\one\Desktop".into(),
                },
                Pin {
                    home: Home::Downloads,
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
    fn middle(&self, spot: Spot) -> (f32, f32) {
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
        let y = self.f.row_y(self.f.at_pane(), row) + 10.;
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
    assert_eq!(s.f.state(0).unwrap().step, words::CLEAR_FILTER);
    s.press(Spot::Step(0));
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
    assert_eq!(crumbs(&s), ["Home", "Projects", "Sable"]);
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
#[test]
fn many_files_are_opened_only_after_a_yes() {
    let mut s = Stage::new();
    let names = many(40);
    s.show(r"C:\work", &of(&names));
    s.key(Key::Letter('A'), CTRL);
    s.key(Key::Enter, NONE);
    assert!(s.f.wants().is_empty());
    assert!(s.f.status().0.starts_with("Open 40 items?"));
    s.key(Key::Escape, NONE);
    assert!(s.f.question().is_none() && s.chosen().len() == 40);
    s.key(Key::Enter, NONE);
    s.key(Key::Enter, NONE);
    assert!(matches!(&s.f.wants()[..], [Want::Open(f)] if f.len() == 40))
}
#[test]
fn what_lies_in_a_window_never_lies_on_something_else() {
    let mut s = Stage::new();
    let names = many(50);
    s.show(
        r"C:\Users\one\a\rather\long\way\down\to\where\the\files\are",
        &of(&names),
    );
    for split in [false, true] {
        if split {
            s.f.act(Deed::Split);
            s.answer(&of(&names));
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
