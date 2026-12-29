//! Looking below the open folder. Three files are called the same, one in the
//! folder and two below it, and whatever is done with one means that one.
use super::*;
use crate::{
    batch,
    folder::tests::laid,
    menu::{Change, Do, Errand, Menu, On, Said},
    words, Found,
};
use platform_win::listing::{Place, Reached, Trouble};
mod fourth;
mod review;
mod second;
mod third;

const HERE: &str = r"C:\work";
const DIR: u32 = 0x10;
/// A file that was found: the way to its folder, and then as any other.
pub(crate) type Far<'a> = (&'a str, &'a str, u64, i64, u32);
const OWN: [File; 4] = [
    ("Old", 0, 5, DIR),
    ("Photos", 0, 5, DIR),
    ("other.txt", 9, 1, 0),
    ("same.txt", 1, 9, 0),
];
const SAME: [Far; 3] = [
    ("", "same.txt", 1, 9, 0),
    ("Old", "same.txt", 2, 8, 0),
    (r"Photos\2024", "same.txt", 3, 7, 0),
];
/// The three of them, in the order they are shown.
const PATHS: [&str; 3] = [
    r"C:\work\same.txt",
    r"C:\work\Old\same.txt",
    r"C:\work\Photos\2024\same.txt",
];
const BOTH: Mods = Mods {
    shift: true,
    ..CTRL
};

pub(crate) fn part(files: &[Far], reached: Reached, end: bool) -> Found {
    let list = Listing::sample_below(files.iter().copied());
    Found {
        loaded: laid(list, Default::default()),
        reached,
        end,
        held: Arc::new(()),
    }
}
impl Stage {
    /// The search that was asked for since the last look: its number and its
    /// words. Everything that was to end before it is told as well.
    fn sought(&mut self) -> (Option<(u64, String)>, Vec<u64>) {
        let (mut asked, mut ended) = (None, vec![]);
        for want in self.f.wants() {
            match want {
                Want::Below {
                    ticket, path, text, ..
                } => {
                    assert!(asked.is_none(), "one at a time");
                    assert_eq!(path, self.f.pane().path);
                    asked = Some((ticket, text))
                }
                Want::Stop(ticket) => ended.push(ticket),
                _ => {}
            }
        }
        (asked, ended)
    }
    /// Look for a word below as well. The number of the search.
    pub(crate) fn look_below(&mut self, text: &str) -> u64 {
        self.key(Key::Letter('F'), CTRL);
        self.text(text);
        assert!(self.f.wants().is_empty(), "nothing is walked by itself");
        self.key(Key::Letter('F'), CTRL);
        let asked = self.sought().0.expect("a search");
        assert_eq!(asked.1, text);
        asked.0
    }
    pub(crate) fn found(&mut self, ticket: u64, files: &[Far], end: bool) {
        self.found_with(ticket, files, Reached::default(), end)
    }
    pub(crate) fn found_with(&mut self, ticket: u64, files: &[Far], reached: Reached, end: bool) {
        assert!(self.f.found(ticket, Ok(part(files, reached, end))));
        self.f.lay()
    }
    /// The paths of what is shown.
    fn paths(&self) -> Vec<PathBuf> {
        let f = self.f.pane().folder.as_ref().unwrap();
        f.rows.iter().map(|i| f.path_of(*i)).collect()
    }
    fn picked_paths(&self) -> Vec<PathBuf> {
        let f = self.f.pane().folder.as_ref().unwrap();
        f.picked().into_iter().map(|i| f.path_of(i)).collect()
    }
    fn top(&self) -> f64 {
        self.f.pane().folder.as_ref().unwrap().top
    }
}
/// The second pane shows the folder, and looks through nothing. The first one
/// goes on with what it has found.
#[test]
fn a_second_pane_does_not_look_for_itself() {
    let mut s = on_stage();
    s.f.reach_row(0, 0, Reach::Only);
    s.f.act(Deed::Split);
    assert_eq!(s.answer(&OWN), Path::new(HERE));
    assert!(s.sought().0.is_none());
    let panes = s.f.panes();
    assert!(panes[0].is_found() && !panes[1].is_below());
    assert_eq!((s.names().len(), s.chosen()), (4, vec!["same.txt".into()]))
}
/// A folder in which all three were found.
fn on_stage() -> Stage {
    let mut s = Stage::new();
    s.f.motion = false;
    s.f.can = crate::menu::Can {
        copy: true,
        change: true,
        rename: true,
        bin: true,
        paste: true,
        guest: true,
    };
    s.show(HERE, &OWN);
    s.f.now += 1.;
    let ticket = s.look_below("same");
    s.found(ticket, &SAME, true);
    s.f.part = Part::List;
    s.f.lay();
    s
}
/// Do something with each of the three, and see that it is the one.
fn each(mut what: impl FnMut(&mut Stage, usize) -> Vec<PathBuf>) {
    for (i, path) in PATHS.iter().enumerate() {
        let mut s = on_stage();
        s.f.reach_row(0, i, Reach::Only);
        s.f.lay();
        s.f.wants();
        assert_eq!(what(&mut s, i), [PathBuf::from(path)], "row {i}")
    }
}
/// What the last key or press has asked for.
fn asked<T>(s: &mut Stage, of: impl Fn(Want) -> Option<T>) -> T {
    let mut all = s.f.wants().into_iter().filter_map(of);
    all.next().expect("something was asked for")
}
fn change(s: &mut Stage) -> Change {
    asked(s, |w| match w {
        Want::Change(change) => Some(change),
        _ => None,
    })
}
fn menu(s: &mut Stage, at: (f32, f32)) -> Menu {
    s.f.down(Button::Right, at, 1, NONE);
    s.f.up(Button::Right, at, NONE);
    s.f.lay();
    let wish = asked(s, |w| match w {
        Want::Menu(wish) => Some(wish),
        _ => None,
    });
    Menu::new(&s.f, wish, None)
}
fn row_of(m: &Menu, name: &str) -> usize {
    let at = m.rows.iter().position(|r| r.name == name);
    at.unwrap_or_else(|| panic!("no {name}"))
}

// Each deed on one of three files with one name.

#[test]
fn it_is_opened_by_the_keys_and_by_two_presses() {
    let opened = |s: &mut Stage| {
        asked(s, |w| match w {
            Want::Open(paths) => Some(paths),
            _ => None,
        })
    };
    each(|s, _| {
        s.key(Key::Enter, NONE);
        opened(s)
    });
    each(|s, i| {
        let at = s.row(i, false);
        s.click(at, NONE);
        s.f.down(Button::Left, at, 2, NONE);
        s.f.up(Button::Left, at, NONE);
        opened(s)
    })
}
#[test]
fn it_is_copied_cut_and_thrown_away() {
    each(|s, _| {
        s.key(Key::Letter('C'), CTRL);
        match change(s) {
            Change::Copy(paths) => paths,
            other => panic!("{other:?}"),
        }
    });
    each(|s, _| {
        s.key(Key::Letter('X'), CTRL);
        match change(s) {
            Change::Cut(paths) => paths,
            other => panic!("{other:?}"),
        }
    });
    each(|s, _| {
        s.key(Key::Delete, NONE);
        match change(s) {
            Change::Recycle(paths) => paths,
            other => panic!("{other:?}"),
        }
    });
    // For good, from the menu, which asks again.
    each(|s, i| {
        let at = s.row(i, false);
        let m = menu(s, at);
        let what = m.rows[row_of(&m, "Delete permanently")].what.clone();
        assert!(s.f.carry_out(&m.wish.on, &what));
        match change(s) {
            Change::Delete(paths) => paths,
            other => panic!("{other:?}"),
        }
    })
}
#[test]
fn its_path_and_its_properties_are_its_own() {
    each(|s, _| {
        s.key(Key::Letter('C'), BOTH);
        let text = asked(s, |w| match w {
            Want::Copy(text) => Some(text),
            _ => None,
        });
        vec![text.trim_matches('"').into()]
    });
    each(|s, _| {
        s.key(Key::Enter, ALT);
        asked(s, |w| match w {
            Want::Errand(Errand::Properties(paths)) => Some(paths),
            _ => None,
        })
    })
}
#[test]
fn it_is_looked_into() {
    each(|s, _| {
        s.key(Key::Space, NONE);
        asked(s, |w| match w {
            Want::Peek(ask) => Some(vec![ask.path]),
            _ => None,
        })
    });
    // And beside the list, where the arrows go on.
    let mut s = on_stage();
    s.f.reach_row(0, 0, Reach::Only);
    s.f.act(Deed::Beside);
    s.f.lay();
    let mut seen = vec![];
    for _ in PATHS {
        s.f.now += 1.;
        s.f.step(0.01);
        s.f.lay();
        seen.extend(s.f.wants().into_iter().filter_map(|w| match w {
            Want::Peek(ask) => Some(ask.path),
            _ => None,
        }));
        s.key(Key::Down, NONE)
    }
    seen.dedup();
    assert_eq!(seen, PATHS.map(PathBuf::from))
}
#[test]
fn it_is_dragged_out() {
    each(|s, i| {
        let at = s.row(i, false);
        s.f.down(Button::Left, at, 1, NONE);
        s.f.moved((at.0 + 20., at.1), NONE);
        asked(s, |w| match w {
            Want::Drag(picked, _) => Some(picked.paths()),
            _ => None,
        })
    })
}
#[test]
fn it_gets_a_name_beside_its_own_neighbours() {
    each(|s, i| {
        s.key(Key::F(2), NONE);
        s.key(Key::Letter('A'), CTRL);
        s.text("new.txt");
        s.key(Key::Enter, NONE);
        let Change::Rename(number, all) = change(s) else {
            panic!()
        };
        assert_eq!(all[0].1, "new.txt");
        // The others are called as before.
        let new = Path::new(PATHS[i]).with_file_name("new.txt");
        let now = s.paths();
        for (k, path) in PATHS.iter().enumerate() {
            let is = if k == i { &*new } else { Path::new(path) };
            assert_eq!(now[k], is)
        }
        s.f.renamed(number, &[]);
        assert_eq!(s.picked_paths(), [new]);
        vec![all[0].0.clone()]
    });
    // A name that another one has in another folder is free. In its own it is
    // not.
    let mut s = Stage::new();
    s.f.can.rename = true;
    s.show(HERE, &OWN);
    let ticket = s.look_below("txt");
    let mut more = SAME.to_vec();
    more.push(("Old", "plan.txt", 4, 6, 0));
    s.found(ticket, &more, true);
    s.f.part = Part::List;
    let name = |s: &mut Stage, path: &str| {
        let row = s.paths().iter().position(|p| p == Path::new(path));
        s.f.reach_row(0, row.unwrap(), Reach::Only);
        s.f.lay();
        s.key(Key::F(2), NONE);
        s.key(Key::Letter('A'), CTRL);
        s.text("PLAN.txt");
        s.key(Key::Enter, NONE);
        let wants = s.f.wants();
        let gives = wants
            .iter()
            .any(|w| matches!(w, Want::Change(Change::Rename(..))));
        if s.f.is_naming() {
            s.key(Key::Escape, NONE)
        }
        gives
    };
    assert!(!name(&mut s, PATHS[1]), "it is taken there");
    assert!(name(&mut s, PATHS[0]) && name(&mut s, PATHS[2]))
}
#[test]
fn its_picture_and_its_icon_are_asked_for_by_its_own_path() {
    let mut s = on_stage();
    s.key(Key::Letter('2'), BOTH);
    let asked = s.f.pictureless(false);
    let paths: Vec<_> = asked[0].files.iter().map(|f| f.1.clone()).collect();
    assert_eq!(paths, PATHS.map(PathBuf::from));
    // Each has the folder it lies in under its name, but the one that lies
    // here.
    let ways: Vec<f32> = s.f.layout.panes[0].tiles.iter().map(|t| t.way).collect();
    assert!(ways[0] == 0. && ways[1] > 0. && ways[2] > ways[1]);
    let mut s = Stage::new();
    s.show(HERE, &[]);
    let ticket = s.look_below("exe");
    let all = SAME.map(|f| (f.0, "same.exe", f.2, f.3, f.4));
    s.found(ticket, &all, true);
    let (own, _) = s.f.missing();
    let paths: Vec<_> = own[0].files.iter().map(|f| f.1.clone()).collect();
    assert_eq!(paths, PATHS.map(|p| PathBuf::from(p).with_extension("exe")))
}
#[test]
fn the_menu_is_about_it_and_leads_to_its_folder() {
    each(|s, i| {
        let at = s.row(i, false);
        let m = menu(s, at);
        let On::Files(p) = &m.wish.on else { panic!() };
        // Whoever is asked for its own rows hears of the folder it lies in.
        let folder = Path::new(PATHS[i]).parent().unwrap();
        assert_eq!((&*p.folder, p.names().unwrap().len()), (folder, 1));
        assert!(!p.scattered);
        p.paths()
    });
    for (i, path) in PATHS.iter().enumerate() {
        let mut s = on_stage();
        let at = s.row(i, false);
        let mut m = menu(&mut s, at);
        let r = m.row_at(row_of(&m, "Show in folder"));
        m.down((r.x + 60., r.mid()));
        let Said::Do(what) = m.up((r.x + 60., r.mid())) else {
            panic!()
        };
        assert_eq!(what, Do::Deed(Deed::Reveal));
        assert!(s.f.carry_out(&m.wish.on, &what));
        let folder = Path::new(path).parent().unwrap();
        assert_eq!(s.answer(&OWN), folder);
        assert_eq!(s.chosen(), ["same.txt"]);
        assert!(!s.f.pane().is_below() && s.f.pane().filter.text.is_empty());
        // And back to what was found, with the one that was chosen there.
        s.key(Key::Left, ALT);
        assert_eq!(s.answer(&OWN), Path::new(HERE));
        let (ticket, back) = s.sought().0.expect("it looks again");
        assert_eq!((&*back, &*s.f.pane().filter.text), ("same", "same"));
        s.found(ticket, &SAME, true);
        assert_eq!(s.picked_paths(), [PathBuf::from(path)])
    }
}
#[test]
fn only_the_one_that_was_cut_is_faint() {
    for (i, path) in PATHS.iter().enumerate() {
        let mut s = on_stage();
        let path = Path::new(path);
        let cut = [(
            path.parent().unwrap().to_owned(),
            [OsString::from("same.txt")].into_iter().collect(),
        )];
        s.f.shared.borrow_mut().cut = cut.into_iter().collect();
        s.f.mark_cut();
        let f = s.f.pane().folder.as_ref().unwrap();
        let faint: Vec<bool> = f.rows.iter().map(|e| f.cut.has(*e)).collect();
        assert_eq!(faint, [0, 1, 2].map(|k| k == i))
    }
}
#[test]
fn it_goes_when_it_is_gone_and_comes_back() {
    for (i, path) in PATHS.iter().enumerate() {
        let mut s = on_stage();
        s.f.reach_row(0, i, Reach::Only);
        let acts = s.f.acts();
        let path = PathBuf::from(path);
        s.f.settled(std::slice::from_ref(&path), &[], Some(acts));
        s.f.lay();
        let mut left = PATHS.map(PathBuf::from).to_vec();
        left.remove(i);
        assert_eq!(s.paths(), left);
        // The next one is chosen, or the last.
        assert_eq!(s.picked_paths(), [left[i.min(1)].clone()]);
        assert!(s.f.tally().starts_with("1 of 2"), "{}", s.f.tally());
        // It was taken back.
        s.f.settled(&[], std::slice::from_ref(&path), Some(s.f.acts()));
        s.f.lay();
        assert_eq!(s.paths(), PATHS.map(PathBuf::from));
        assert_eq!(s.picked_paths(), std::slice::from_ref(&path));
        // One that turns out to be gone when it is used.
        s.f.is_gone(&path);
        s.f.lay();
        assert_eq!(s.paths(), left);
        // Another search finds it again where it is there after all.
        s.key(Key::F(5), NONE);
        let ticket = s.sought().0.unwrap().0;
        assert_eq!(s.paths(), left);
        s.found(ticket, &SAME, true);
        assert_eq!(s.paths(), PATHS.map(PathBuf::from))
    }
}
#[test]
fn a_name_given_elsewhere_is_that_of_the_one_file() {
    for (i, path) in PATHS.iter().enumerate() {
        let mut s = on_stage();
        let old = PathBuf::from(path);
        let new = old.with_file_name("same 2.txt");
        s.f.settled(std::slice::from_ref(&old), std::slice::from_ref(&new), None);
        s.f.lay();
        let mut now = PATHS.map(PathBuf::from);
        now[i] = new.clone();
        assert_eq!(s.paths(), now);
        // The step back gives it the old one.
        s.f.settled(&[new], &[old], None);
        s.f.lay();
        assert_eq!(s.paths(), PATHS.map(PathBuf::from))
    }
}

// Several of them at once.

#[test]
fn several_of_different_folders_are_each_meant_by_their_own_path() {
    let mut s = on_stage();
    s.key(Key::Letter('A'), CTRL);
    s.key(Key::Letter('C'), CTRL);
    assert_eq!(
        change(&mut s),
        Change::Copy(PATHS.map(PathBuf::from).into())
    );
    let at = s.row(1, false);
    let m = menu(&mut s, at);
    let On::Files(p) = &m.wish.on else { panic!() };
    assert!(p.scattered && p.names().is_none());
    assert_eq!(p.paths(), PATHS.map(PathBuf::from));
    assert!(m.rows.iter().all(|r| r.name != "Show in folder"));
    // The command says why it does not.
    s.f.act(Deed::Reveal);
    assert_eq!(s.f.note.as_deref(), Some(words::SEVERAL_FOLDERS))
}
#[test]
fn many_names_clash_only_within_one_folder() {
    let mut s = on_stage();
    let turn = |s: &mut Stage, from: &str, to: &str| {
        for (i, text) in [(batch::FIND, from), (batch::REPLACE, to)] {
            s.press(Spot::Batch(batch::Press::Field(i)));
            s.key(Key::Letter('A'), CTRL);
            s.text(text)
        }
    };
    s.key(Key::Letter('A'), CTRL);
    s.key(Key::F(2), NONE);
    turn(&mut s, "same", "trip");
    let b = s.f.batch().unwrap();
    assert!(b.is_ready() && (0..3).all(|i| b.line(i).2.is_none()));
    s.key(Key::Enter, NONE);
    let Change::Rename(_, all) = change(&mut s) else {
        panic!()
    };
    assert_eq!(all, PATHS.map(|p| (p.into(), "trip.txt".into())));
    // Two in one folder cannot both have it, and neither can one where another
    // file has it already.
    let mut s = Stage::new();
    s.f.can.rename = true;
    s.show(HERE, &OWN);
    let ticket = s.look_below("s");
    let all = [
        ("", "x-s.txt", 1, 9, 0),
        ("Old", "xs.txt", 1, 9, 0),
        ("Old", "x--s.txt", 1, 9, 0),
        ("Photos", "x---s.txt", 1, 9, 0),
        ("Photos", "XS.txt", 1, 9, 0),
    ];
    s.found(ticket, &all, true);
    s.f.part = Part::List;
    s.key(Key::Letter('A'), CTRL);
    let there = Path::new(r"C:\work\Photos\XS.txt");
    let row = s.paths().iter().position(|p| p == there).unwrap();
    s.f.reach_row(0, row, Reach::Add(false));
    s.f.lay();
    s.key(Key::F(2), NONE);
    turn(&mut s, "-", "");
    let b = s.f.batch().unwrap();
    let mut bad: Vec<_> = (0..4).map(|i| (b.line(i).0, b.line(i).2)).collect();
    bad.sort_by_key(|b| b.0.len());
    use crate::names::Bad;
    assert_eq!(
        bad,
        [
            ("xs.txt", Some(Bad::Twice)),
            ("x-s.txt", None),
            ("x--s.txt", Some(Bad::Twice)),
            ("x---s.txt", Some(Bad::Taken))
        ]
    )
}

// How a search begins, goes on and ends.

#[test]
fn an_empty_list_offers_the_step_and_enter_takes_it() {
    let mut s = Stage::new();
    s.show(HERE, &OWN);
    s.key(Key::Letter('F'), CTRL);
    s.text("plan");
    s.f.now += 60.;
    s.f.step(0.01);
    assert!(s.f.wants().is_empty(), "nothing is walked by itself");
    let state = s.f.state(0).unwrap();
    assert_eq!(state.step, words::LOOK_BELOW);
    s.key(Key::Enter, NONE);
    let ticket = s.sought().0.unwrap().0;
    // It says so once that takes its time.
    assert!(s.f.state(0).is_none());
    s.f.now += 1.;
    s.f.lay();
    assert_eq!(s.f.state(0).unwrap().title, words::looking("plan").title);
    let reached = Reached {
        shut: 3,
        ..Default::default()
    };
    s.found_with(ticket, &[], reached, true);
    let state = s.f.state(0).unwrap();
    assert_eq!(state.step, words::CLEAR_FILTER);
    assert_eq!(state.more, "3 folders couldn’t be opened");
    // The button does the same as the key.
    let mut s = Stage::new();
    s.show(HERE, &OWN);
    s.key(Key::Letter('F'), CTRL);
    s.text("plan");
    s.press(Spot::Step(0));
    assert!(s.sought().0.is_some());
    // A page has nothing below it.
    s.f.act(Deed::Go(Place::Home));
    s.f.wants();
    s.f.act(Deed::Below);
    assert_eq!(s.f.note.as_deref(), Some(words::NOTHING_BELOW));
    assert!(s.sought().0.is_none() && !s.f.pane().is_below())
}
#[test]
fn the_control_at_the_end_of_the_filter_goes_there_and_back() {
    let mut s = Stage::new();
    s.show(HERE, &OWN);
    assert!(
        s.f.control(Spot::Below(0)).is_none(),
        "at rest it is not there"
    );
    s.key(Key::Letter('F'), CTRL);
    s.press(Spot::Below(0));
    // Without a word nothing is looked for yet.
    assert!(s.f.pane().is_below() && s.sought().0.is_none());
    assert_eq!((s.names().len(), s.f.part), (4, Part::Filter));
    s.text("s");
    assert!(s.sought().0.is_none());
    s.f.now += 0.3;
    s.f.step(0.01);
    let (ticket, text) = s.sought().0.unwrap();
    assert_eq!(text, "s");
    s.found(ticket, &SAME, false);
    assert_eq!(s.paths().len(), 3);
    s.press(Spot::Below(0));
    assert_eq!(s.sought(), (None, vec![ticket]));
    // The folder itself again, with its filter.
    assert_eq!(s.names(), ["Photos", "same.txt"]);
    assert!(!s.f.pane().is_found());
    assert!(!s.f.found(ticket, Ok(part(&SAME, Reached::default(), true))));
    // It is as wide as it needs to be in every window.
    for size in [(1180., 760.), (720., 480.), (480., 320.)] {
        s.f.size = size;
        s.f.lay();
        let (below, clear) = (
            s.f.control(Spot::Below(0)).unwrap().at,
            s.f.control(Spot::ClearFilter(0)).unwrap().at,
        );
        let filter = s.f.layout.panes[0].filter;
        assert!(below.right() <= clear.x && clear.right() <= filter.right());
        assert!(below.x > filter.x + 60., "{size:?}: a word has room")
    }
}
#[test]
fn completing_a_condition_revisits_subfolders() {
    for (partial, rest) in [("kind:fil", "e"), ("ext:png", ",txt"), ("size:<1", "0")] {
        let mut s = Stage::new();
        s.show(HERE, &OWN);
        let ticket = s.look_below(partial);
        s.found(ticket, &[], true);
        s.key(Key::End, NONE);
        s.text(rest);
        s.f.now += 1.;
        s.f.step(0.01);
        let (ticket, filter) = s.sought().0.expect("search the full folder tree again");
        assert_eq!(filter, format!("{partial}{rest}"));
        s.found(ticket, &SAME, true);
        assert_eq!(s.paths().len(), SAME.len());
    }
}
#[test]
fn more_letters_narrow_at_once_and_others_look_anew() {
    let mut s = Stage::new();
    s.show(HERE, &OWN);
    let ticket = s.look_below("s");
    let all = [
        ("", "same.txt", 1, 9, 0),
        ("Old", "same.txt", 1, 9, 0),
        ("Old", "sun.txt", 1, 9, 0),
    ];
    s.found(ticket, &all, false);
    s.key(Key::End, NONE);
    s.text("u");
    // The same search goes on, and what it finds further is narrowed too.
    assert_eq!(
        (s.names(), s.sought()),
        (vec!["sun.txt".into()], (None, vec![]))
    );
    let mut more = all.to_vec();
    more.extend([
        ("Photos", "sum.txt", 1, 9, 0),
        ("Photos", "sam.txt", 1, 9, 0),
    ]);
    s.found(ticket, &more, true);
    assert_eq!(s.names(), ["sum.txt", "sun.txt"]);
    // One letter less: all that is known, and nothing is looked for.
    s.key(Key::Backspace, NONE);
    assert_eq!(s.names().len(), 5);
    s.f.now += 1.;
    s.f.step(0.01);
    assert_eq!(s.sought(), (None, vec![]));
    // Another word. What is known of it is there at once, the rest after a
    // short rest of the keys.
    s.key(Key::Backspace, NONE);
    assert_eq!(s.names().len(), 4, "the folder, while there is no word");
    s.text("a");
    s.text("m");
    assert_eq!(s.sought().0, None);
    assert_eq!(s.f.wake_at(), Some(s.f.now + 0.25));
    s.f.now += 0.26;
    s.f.step(0.01);
    assert_eq!(s.sought().0.unwrap().1, "am");
    // A pattern is for the whole name, so more of it may find more.
    let ticket = s.f.pane().below_ticket().unwrap();
    s.found(ticket, &SAME, true);
    s.key(Key::Letter('A'), CTRL);
    s.text("*.t");
    s.f.now += 1.;
    s.f.step(0.01);
    assert_eq!(s.sought().0.unwrap().1, "*.t");
    s.text("xt");
    s.f.now += 1.;
    s.f.step(0.01);
    assert_eq!(s.sought().0.unwrap().1, "*.txt")
}
#[test]
fn escape_ends_the_search_then_the_filter_then_the_choice() {
    for part in [Part::Filter, Part::List] {
        let mut s = Stage::new();
        s.show(HERE, &OWN);
        let ticket = s.look_below("same");
        s.found(ticket, &SAME, false);
        s.f.part = part;
        s.f.reach_row(0, 0, Reach::Only);
        s.f.part = part;
        s.key(Key::Escape, NONE);
        assert_eq!(s.sought(), (None, vec![ticket]));
        assert!(!s.f.pane().is_below() && !s.f.pane().is_found());
        assert_eq!(s.f.pane().filter.text, "same");
        assert_eq!(s.picked_paths(), [PathBuf::from(PATHS[0])]);
        s.key(Key::Escape, NONE);
        assert_eq!((s.names().len(), s.chosen().len()), (4, 1));
        s.key(Key::Escape, NONE);
        assert_eq!(s.chosen().len(), 0)
    }
}
#[test]
fn nobody_waits_for_it_after_that() {
    type Leaves = (&'static str, fn(&mut Stage));
    let ways: [Leaves; 5] = [
        ("another folder", |s| {
            s.f.show(Path::new(r"C:\else"), vec![])
        }),
        ("the folder above", |s| s.key(Key::Up, ALT)),
        ("a page", |s| s.f.act(Deed::Go(Place::Home))),
        ("a closed tab", |s| {
            s.f.close_tab(s.f.tab);
        }),
        ("a drive that is taken out", |s| {
            let ended = s.f.stop_on(Path::new(r"C:\"));
            s.f.wants.extend(ended.into_iter().map(Want::Stop))
        }),
    ];
    for (what, leave) in ways {
        let mut s = Stage::new();
        s.show(r"C:\first", &OWN);
        s.f.open_tab(Path::new(HERE), false);
        s.answer(&OWN);
        let ticket = s.look_below("same");
        s.found(ticket, &SAME[..1], false);
        leave(&mut s);
        assert!(s.sought().1.contains(&ticket), "{what}");
        assert!(!s.f.tickets().contains(&ticket), "{what}");
        assert!(!s.f.found(ticket, Ok(part(&SAME, Reached::default(), true))))
    }
    // A search that was ended from outside says so.
    let mut s = Stage::new();
    s.show(HERE, &OWN);
    let ticket = s.look_below("same");
    s.found(ticket, &SAME, false);
    s.f.stop_on(Path::new(r"C:\"));
    assert_eq!(s.f.tally(), "3 found, stopped. Press F5 to search again");
    s.key(Key::F(5), NONE);
    assert!(s.sought().0.is_some())
}

// What it says, and what stays where it is.

#[test]
fn the_foot_says_how_many_and_a_voice_hears_it_once() {
    let mut s = Stage::new();
    s.show(HERE, &OWN);
    let ticket = s.look_below("same");
    s.f.told = None;
    s.found(ticket, &SAME[..1], false);
    assert_eq!(s.f.tally(), "1 found, still searching");
    s.found(ticket, &SAME, false);
    assert_eq!(
        (s.f.tally(), &s.f.told),
        ("3 found, still searching".into(), &None)
    );
    let reached = Reached {
        shut: 1,
        away: 2,
        ..Default::default()
    };
    s.found_with(ticket, &SAME, reached, true);
    let all = "3 found. 1 folder couldn’t be opened. 2 folders are online only";
    assert_eq!((s.f.tally(), s.f.told.as_deref()), (all.into(), Some(all)))
}
#[test]
fn what_is_looked_at_stays_where_it_is() {
    let ways = many(200);
    let at = |i: usize| (ways[i].as_str(), "same.txt", 1, 9, 0);
    let some: Vec<Far> = (0..200).step_by(2).map(at).collect();
    // What was found keeps its place from part to part.
    let all: Vec<Far> = some
        .iter()
        .copied()
        .chain((1..200).step_by(2).map(at))
        .collect();
    let mut s = Stage::new();
    s.show(HERE, &OWN);
    let ticket = s.look_below("same");
    s.found(ticket, &some, false);
    // The one under the keyboard.
    s.f.part = Part::List;
    s.f.reach_row(0, 60, Reach::Only);
    s.f.lay();
    let (path, down) = (s.paths()[60].clone(), 60. * 28. - s.top());
    s.found(ticket, &all, false);
    assert_eq!(s.picked_paths(), std::slice::from_ref(&path));
    let row = s.paths().iter().position(|p| *p == path).unwrap();
    assert_eq!((row, row as f64 * 28. - s.top()), (120, down));
    // The one under the pointer, whatever is chosen elsewhere.
    let mut s = Stage::new();
    s.show(HERE, &OWN);
    let ticket = s.look_below("same");
    s.found(ticket, &some, false);
    let over = s.row(5, false);
    s.f.moved(over, NONE);
    s.f.lay();
    let path = s.paths()[5].clone();
    s.found(ticket, &all, false);
    let Some(Spot::Row(0, row)) = s.f.over else {
        panic!("{:?}", s.f.over)
    };
    assert_eq!((s.paths()[row].clone(), s.f.spot(over)), (path, s.f.over));
    // While a button is down nothing moves, and then all of it is there.
    let mut s = Stage::new();
    s.show(HERE, &OWN);
    let ticket = s.look_below("same");
    s.found(ticket, &some, false);
    let at = s.row(5, false);
    s.f.down(Button::Left, at, 1, NONE);
    s.found(ticket, &all, true);
    assert_eq!(s.paths().len(), 100);
    s.f.up(Button::Left, at, NONE);
    s.f.step(0.01);
    assert_eq!(s.paths().len(), 200)
}
#[test]
fn a_part_that_knows_less_takes_nothing_away() {
    let mut s = on_stage();
    s.key(Key::F(5), NONE);
    let ticket = s.sought().0.unwrap().0;
    s.found(ticket, &SAME[..1], false);
    assert_eq!(s.paths().len(), 3);
    // Only the end says what is there no more.
    s.found(ticket, &SAME[1..], true);
    assert_eq!(s.paths(), [PATHS[1], PATHS[2]].map(PathBuf::from))
}
#[test]
fn at_the_limit_it_says_so_and_more_letters_look_anew() {
    let mut s = Stage::new();
    s.show(HERE, &OWN);
    let ticket = s.look_below("s");
    let full = Reached {
        full: true,
        ..Default::default()
    };
    s.found_with(ticket, &SAME, full, true);
    assert_eq!(
        s.f.tally(),
        "3 found. There are more results. Type more to narrow it down"
    );
    s.key(Key::End, NONE);
    s.text("a");
    assert_eq!(s.names().len(), 3);
    s.f.now += 1.;
    s.f.step(0.01);
    assert_eq!(s.sought().0.unwrap().1, "sa")
}

// What has no place among results.

#[test]
fn nothing_can_be_put_among_them_and_it_says_why() {
    let mut s = on_stage();
    for (key, m) in [('V', CTRL), ('N', BOTH)] {
        s.f.note = None;
        s.key(Key::Letter(key), m);
        assert!(s.f.wants().is_empty(), "{key}");
        assert_eq!(s.f.note.as_deref(), Some(words::NO_PLACE), "{key}")
    }
    let list = s.f.layout.panes[0].list;
    let empty = (list.x + 40., list.foot() - 60.);
    let m = menu(&mut s, empty);
    assert!(matches!(&m.wish.on, On::Found(p) if p == Path::new(HERE)));
    for name in ["Paste", "New folder"] {
        let r = &m.rows[row_of(&m, name)];
        assert_eq!(r.stand, crate::menu::Stand::Off, "{name}")
    }
    // Files that are dragged there.
    let c = crate::drag::tests::cargo(&[r"C:\else\x.txt"]);
    assert_eq!(s.f.drag_over(empty, NONE, &c), None);
    assert_eq!(s.f.drag_label().unwrap().0, words::NO_DROP);
    let file = s.row(1, false);
    assert_eq!(s.f.drag_over(file, NONE, &c), None);
    s.f.drag_leaves();
    // A folder that was found takes them.
    let mut s = Stage::new();
    s.show(HERE, &OWN);
    let ticket = s.look_below("in");
    s.found(ticket, &[("Old", "Inner", 0, 1, DIR)], true);
    let at = s.row(0, false);
    let to = s.f.drag_over(at, NONE, &c).unwrap().1;
    assert_eq!(to, Path::new(r"C:\work\Old\Inner"))
}
#[test]
fn a_folder_that_cannot_be_read_any_more_says_so() {
    let mut s = Stage::new();
    s.show(HERE, &OWN);
    let ticket = s.look_below("same");
    s.found(ticket, &SAME[..1], false);
    assert!(s.f.found(ticket, Err(Trouble::Refused)));
    assert!(!s.f.pane().is_below());
    // The folder is read again, and that says what is wrong.
    let again = s.f.wants();
    assert!(again.iter().any(|w| matches!(w, Want::Read { .. })))
}
#[test]
fn hidden_files_that_are_shown_now_are_looked_for_too() {
    let mut s = on_stage();
    s.f.act(Deed::Hidden);
    s.f.take_choices();
    assert!(s.sought().0.is_some());
    // Without a search nothing begins.
    s.key(Key::Escape, NONE);
    s.f.wants();
    s.f.act(Deed::Hidden);
    s.f.take_choices();
    assert!(s.sought().0.is_none())
}
#[test]
fn the_folder_has_another_name_now() {
    let mut s = on_stage();
    s.f.go_along(&[(HERE.into(), r"C:\play".into())]);
    let (ticket, _) = s.sought().0.expect("it looks there");
    assert_eq!(s.f.pane().path, Path::new(r"C:\play"));
    s.found(ticket, &SAME, true);
    assert_eq!(s.paths()[1], Path::new(r"C:\play\Old\same.txt"))
}
