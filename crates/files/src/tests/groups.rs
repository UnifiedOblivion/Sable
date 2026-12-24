//! Files under headings: what the keys, the pointer and the filter do with
//! them, in rows and as icons.
use super::*;
use crate::{folder::tests::in_order, groups::HEADING, Heading, Rect};
use platform_win::listing::Head;

const DAY: i64 = 86_400 * 10_000_000;
/// One group of each kind there is of sizes: two files in the third.
const SIZED: [File; 6] = [
    ("Folder", 0, 5, 0x10),
    ("a.txt", 0, 4, 0),
    ("b.txt", 30, 3, 0),
    ("c.png", 20, 2, 0),
    ("d.zip", 2 << 20, 2, 0),
    (".hidden", 1, 1, 2),
];
impl Stage {
    pub fn group(&mut self, by: Option<By>) {
        self.f.act(Deed::Group(by));
        self.sorted()
    }
    /// Answer whoever waits for an order.
    fn sorted(&mut self) {
        for want in self.f.wants() {
            if let Want::Order {
                ticket,
                list,
                names,
                sort,
            } = want
            {
                self.f.ordered(ticket, in_order(&list, &names, sort))
            }
        }
        self.f.lay()
    }
    fn heads(&self) -> &[Heading] {
        &self.f.layout.panes[self.f.at_pane()].headings
    }
    fn titles(&self) -> Vec<(&str, usize, bool)> {
        let all = self.heads().iter();
        all.map(|h| (&*h.name, h.count, h.folded)).collect()
    }
    /// The heading the keyboard is on, or the file.
    fn on(&self) -> String {
        let f = self.f.pane().folder.as_ref().unwrap();
        match (f.on_head, f.cursor) {
            (Some(of), _) => format!("[{}]", f.said_of(of).unwrap()),
            (_, Some(i)) => f.list.shown(i as usize).into_owned(),
            _ => String::new(),
        }
    }
    fn head(&self, name: &str) -> Spot {
        let h = self.heads().iter().find(|h| h.name == name);
        Spot::Group(self.f.at_pane(), h.expect(name).of)
    }
    pub fn mark(&self, name: &str) -> Spot {
        match self.head(name) {
            Spot::Group(pane, of) => Spot::FoldGroup(pane, of),
            _ => unreachable!(),
        }
    }
    /// The words of a heading, beside its mark.
    pub fn words_of(&self, name: &str) -> (f32, f32) {
        let at = self.f.control(self.head(name)).unwrap().at;
        (at.x + 60., at.mid())
    }
}
fn by_size() -> Stage {
    let mut s = Stage::new();
    s.show(r"C:\work", &SIZED);
    s.group(Some(By::Size));
    s
}

#[test]
fn the_keys_go_from_heading_to_file_and_on() {
    let mut s = by_size();
    let all = [
        ("Folders", 1, false),
        ("1 to 10 MB", 1, false),
        ("Under 100 KB", 2, false),
        ("Empty", 1, false),
    ];
    assert_eq!(s.titles(), all);
    assert_eq!(s.names(), ["Folder", "d.zip", "b.txt", "c.png", "a.txt"]);
    let mut went = vec![];
    s.key(Key::Home, NONE);
    for _ in 0..8 {
        s.key(Key::Down, NONE);
        went.push(s.on())
    }
    let way = [
        "[1 to 10 MB, 1 item]",
        "d.zip",
        "[Under 100 KB, 2 items]",
        "b.txt",
        "c.png",
        "[Empty, 1 item]",
        "a.txt",
        "a.txt",
    ];
    assert_eq!(went, way);
    // And back the same way, to the very first heading.
    for on in way.iter().rev().skip(2) {
        s.key(Key::Up, NONE);
        assert_eq!(s.on(), *on)
    }
    s.key(Key::Up, NONE);
    assert_eq!((&*s.on(), s.chosen().len()), ("Folder", 1));
    s.key(Key::Up, NONE);
    s.key(Key::Up, NONE);
    // Nothing is chosen on a heading: nobody acts on a group by accident.
    assert_eq!((&*s.on(), s.chosen().len()), ("[Folders, 1 item]", 0));
    // Whoever reaches from file to file goes past them.
    s.key(Key::Home, NONE);
    s.key(Key::Down, SHIFT);
    s.key(Key::Down, SHIFT);
    assert_eq!(s.chosen(), ["Folder", "d.zip", "b.txt"]);
    // A word typed finds a file, from a heading as well.
    s.key(Key::Home, NONE);
    s.key(Key::Down, NONE);
    s.text("a");
    assert_eq!((&*s.on(), s.chosen().len()), ("a.txt", 1))
}
#[test]
fn a_heading_folds_and_opens_by_key() {
    let mut s = by_size();
    s.key(Key::End, NONE);
    s.key(Key::Up, NONE);
    s.key(Key::Up, NONE);
    assert_eq!(s.on(), "c.png");
    // To the left of a file is its heading, and there it folds.
    s.key(Key::Left, NONE);
    assert_eq!(s.on(), "[Under 100 KB, 2 items]");
    s.key(Key::Left, NONE);
    assert_eq!(s.names(), ["Folder", "d.zip", "a.txt"]);
    assert_eq!(s.titles()[2], ("Under 100 KB", 2, true));
    // What it says of the folder does not change with that.
    assert_eq!(s.f.status().0, words::items(5));
    s.key(Key::Down, NONE);
    assert_eq!(s.on(), "[Empty, 1 item]");
    s.key(Key::Up, NONE);
    s.key(Key::Right, NONE);
    assert_eq!((s.names().len(), &*s.on()), (5, "[Under 100 KB, 2 items]"));
    s.key(Key::Right, NONE);
    assert_eq!((&*s.on(), s.chosen().len()), ("b.txt", 1));
    // A key that is held down folds nothing.
    s.f.key(Key::Left, NONE, true);
    s.f.key(Key::Left, NONE, true);
    s.f.key(Key::Enter, NONE, true);
    assert_eq!(s.names().len(), 5);
    s.key(Key::Enter, NONE);
    assert_eq!(s.names().len(), 3);
    s.key(Key::Enter, NONE);
    assert_eq!(s.names().len(), 5);
    // Space chooses all of it, and with Ctrl the next one beside it.
    s.key(Key::Space, NONE);
    assert_eq!(s.chosen(), ["b.txt", "c.png"]);
    s.key(Key::Down, CTRL);
    s.key(Key::Down, CTRL);
    s.key(Key::Down, CTRL);
    assert_eq!(s.on(), "[Empty, 1 item]");
    s.key(Key::Space, CTRL);
    assert_eq!(s.chosen(), ["b.txt", "c.png", "a.txt"]);
    s.key(Key::Space, CTRL);
    assert_eq!(s.chosen(), ["b.txt", "c.png"])
}
#[test]
fn with_all_groups_folded_the_keys_still_lead_somewhere() {
    let mut s = by_size();
    for name in ["Folders", "1 to 10 MB", "Under 100 KB", "Empty"] {
        s.press(s.mark(name))
    }
    assert!(s.names().is_empty());
    // It is no empty folder.
    assert_eq!((s.heads().len(), s.f.state(0).is_none()), (4, true));
    s.key(Key::Down, NONE);
    assert_eq!(s.on(), "[Folders, 1 item]");
    for key in [Key::PageDown, Key::End, Key::PageUp, Key::Home, Key::Up] {
        s.key(key, NONE);
        assert!(s.chosen().is_empty())
    }
    s.key(Key::Letter('A'), CTRL);
    assert!(s.chosen().is_empty());
    s.key(Key::Down, NONE);
    s.key(Key::Enter, NONE);
    assert_eq!(s.names().len(), 1)
}
#[test]
fn the_pointer_chooses_a_group_and_folds_it() {
    let mut s = by_size();
    s.click(s.words_of("Under 100 KB"), NONE);
    assert_eq!(s.chosen(), ["b.txt", "c.png"]);
    s.click(s.words_of("Folders"), CTRL);
    assert_eq!(s.chosen(), ["Folder", "b.txt", "c.png"]);
    // One file less, and the heading makes the group whole again.
    s.click(s.row(2, false), CTRL);
    assert_eq!(s.chosen(), ["Folder", "c.png"]);
    s.click(s.words_of("Under 100 KB"), CTRL);
    assert_eq!(s.chosen().len(), 3);
    s.click(s.words_of("Under 100 KB"), CTRL);
    assert_eq!(s.chosen(), ["Folder"]);
    // The right button keeps what is chosen with it.
    s.click(s.words_of("Under 100 KB"), SHIFT);
    s.f.down(Button::Right, s.words_of("Folders"), 1, NONE);
    s.f.up(Button::Right, s.words_of("Folders"), NONE);
    s.f.lay();
    assert_eq!(s.chosen().len(), 3);
    s.f.wants();
    // Files that fold away are not chosen any more.
    s.press(s.mark("Under 100 KB"));
    assert_eq!(s.chosen(), ["Folder"]);
    // A folded group opens before its files are chosen.
    s.click(s.words_of("Under 100 KB"), NONE);
    assert_eq!((s.names().len(), s.chosen().len()), (5, 2));
    // Twice on the words is once on the mark.
    let at = s.words_of("Empty");
    s.f.down(Button::Left, at, 1, NONE);
    s.f.up(Button::Left, at, NONE);
    s.f.down(Button::Left, at, 2, NONE);
    s.f.up(Button::Left, at, NONE);
    s.f.lay();
    assert_eq!((s.names().len(), s.chosen().len()), (4, 0))
}
#[test]
fn a_filter_and_groups_get_along() {
    let mut s = by_size();
    s.press(s.mark("Under 100 KB"));
    s.f.part = Part::Filter;
    s.text("t");
    assert_eq!(s.titles(), [("Under 100 KB", 1, true), ("Empty", 1, false)]);
    assert_eq!(s.names(), ["a.txt"]);
    assert_eq!(s.f.status().0, words::shown(2, 5));
    // The last file left lies in it. The heading stays and says so.
    s.f.part = Part::Filter;
    s.key(Key::Backspace, NONE);
    s.text("b.");
    assert_eq!(s.titles(), [("Under 100 KB", 1, true)]);
    assert!(s.names().is_empty() && s.f.state(0).is_none());
    s.key(Key::Escape, NONE);
    assert_eq!(s.heads().len(), 4);
    // Somebody outside points at a file in it.
    let work = Path::new(r"C:\work");
    assert!(s.f.point_out(work, vec!["c.png".into()]));
    s.f.lay();
    assert_eq!((s.names().len(), s.chosen()), (5, vec!["c.png".into()]))
}
#[test]
fn groups_go_the_way_of_what_they_are_sorted_by() {
    let mut s = by_size();
    // Something else is the order in each group, and theirs stays.
    s.f.act(Deed::Sort(By::Name));
    s.sorted();
    assert_eq!(s.names(), ["Folder", "d.zip", "c.png", "b.txt", "a.txt"]);
    assert_eq!(s.titles()[1].0, "1 to 10 MB");
    // The same thing turns them with it. Folders stay before all others.
    s.f.act(Deed::Sort(By::Size));
    s.sorted();
    assert_eq!(s.names(), ["Folder", "d.zip", "b.txt", "c.png", "a.txt"]);
    s.press(s.mark("1 to 10 MB"));
    s.f.act(Deed::Sort(By::Size));
    s.sorted();
    assert_eq!(s.names(), ["Folder", "a.txt", "c.png", "b.txt"]);
    assert_eq!(s.titles()[3], ("1 to 10 MB", 1, true));
    s.group(Some(By::Kind));
    let titles: Vec<_> = s.titles().iter().map(|t| t.0.to_string()).collect();
    assert_eq!(titles, ["Folders", "PNG File", "TXT File", "ZIP File"]);
    s.group(None);
    assert!(s.heads().is_empty());
    assert_eq!(s.names().len(), 5);
    // A page of Sable's own has no files to put together.
    s.f.show(&Place::Home.path(), vec![]);
    s.f.lay();
    s.f.wants();
    s.f.act(Deed::Group(Some(By::Size)));
    s.f.lay();
    assert!(s.f.wants().is_empty() && s.heads().is_empty())
}
#[test]
fn a_folder_is_left_and_found_with_its_groups() {
    let mut s = by_size();
    s.press(s.mark("Under 100 KB"));
    // A folder below is shown the same way, and folds nothing of its own.
    s.show(r"C:\work\Folder", &SIZED);
    assert_eq!((s.heads().len(), s.names().len()), (4, 5));
    s.key(Key::Left, ALT);
    // The worker finds the icons of what will be seen, not of what is folded.
    let l = loaded(
        &SIZED,
        Sort {
            group: Some(By::Size),
            ..Default::default()
        },
    );
    let going = s.f.pane().going.as_ref().unwrap().ticket;
    let first = s.f.first(going).unwrap();
    let names = |files: Vec<u32>| -> Vec<String> {
        let name = |i| l.list.shown(i as usize).into_owned();
        files.into_iter().map(name).collect()
    };
    let first = first.files(&l, &crate::Choices::default());
    assert_eq!(names(first), ["Folder", "d.zip", "a.txt"]);
    s.answer(&SIZED);
    assert_eq!(s.names(), ["Folder", "d.zip", "a.txt"]);
    // It is read again because something in it changed: a file more in the
    // folded group, and the only one of another gone.
    s.key(Key::Home, NONE);
    s.key(Key::Down, NONE);
    s.key(Key::Down, NONE);
    s.key(Key::Down, NONE);
    assert_eq!(s.on(), "[Under 100 KB, 2 items]");
    let mut files = SIZED.to_vec();
    files[4] = ("e.txt", 5, 5, 0);
    s.f.look_again(Path::new(r"C:\work"));
    s.answer(&files);
    assert_eq!(s.titles()[1], ("Under 100 KB", 3, true));
    assert_eq!(s.on(), "[Under 100 KB, 3 items]");
    // And one whose group is gone is on nothing.
    s.f.look_again(Path::new(r"C:\work"));
    s.answer(&files[..1]);
    assert_eq!((s.heads().len(), &*s.on()), (1, ""))
}
#[test]
fn a_day_later_the_groups_of_dates_are_made_anew() {
    let now = platform_win::listing::now_ticks();
    let files = [("new.txt", 1, now, 0), ("old.txt", 1, now - 800 * DAY, 0)];
    let mut s = Stage::new();
    s.f.today = Moment::now();
    s.show(r"C:\work", &files);
    s.group(Some(By::Modified));
    assert_eq!((s.titles()[0], s.heads().len()), (("Today", 1, false), 2));
    s.f.lay();
    assert!(s.f.wants().is_empty());
    s.f.today.days += 1;
    s.f.lay();
    let wants = s.f.wants();
    assert!(matches!(wants[..], [Want::Read { .. }]));
    // It asks once.
    s.f.lay();
    assert!(s.f.wants().is_empty());
    let folder = s.f.pane().folder.as_ref().unwrap();
    let heads = &folder.groups.as_ref().unwrap().heads;
    assert!(heads.iter().all(|h| matches!(h, Head::Age(_))))
}
#[test]
fn icons_stand_under_headings_too() {
    let mut s = Stage::new();
    let names = many(40);
    let size = |i: usize| [0, 5, 2 << 20][i % 3];
    let files: Vec<File> = names
        .iter()
        .enumerate()
        .map(|(i, n)| (n.as_str(), size(i), 1, 0))
        .collect();
    s.show(r"C:\work", &files);
    s.f.act(Deed::Look(Shape::Icons(96)));
    s.f.lay();
    s.group(Some(By::Size));
    let n = s.f.grid(0).across;
    assert!(n > 3 && 13 % n > 0, "{n}");
    // 13 large ones, 13 small ones and 14 empty ones.
    s.key(Key::Home, NONE);
    s.key(Key::Right, NONE);
    let row = |s: &Stage| {
        let f = s.f.pane().folder.as_ref().unwrap();
        f.cursor_row().unwrap()
    };
    let mut lines = 1;
    while s.f.pane().folder.as_ref().unwrap().on_head.is_none() {
        s.key(Key::Down, NONE);
        lines += 1
    }
    assert_eq!(lines, 13_usize.div_ceil(n) + 1);
    assert_eq!(s.on(), "[Under 100 KB, 13 items]");
    s.key(Key::Up, NONE);
    assert_eq!(row(&s), 12 / n * n);
    s.key(Key::Down, NONE);
    s.key(Key::Down, NONE);
    assert_eq!(row(&s), 13);
    // The first of a line leads to the end of the line before it, across a
    // heading as well.
    s.key(Key::Left, NONE);
    assert_eq!(row(&s), 12);
    s.click(s.words_of("Under 100 KB"), NONE);
    assert_eq!(s.chosen().len(), 13)
}
/// Every place in a folder with groups, by trying it: folded or not, in rows
/// and in grids, wherever it is scrolled to.
#[test]
fn what_is_in_sight_is_what_is_drawn_there() {
    let names = many(60);
    // Groups of one, of seven and of fifty-two.
    let size = |i: usize| match i {
        0 => 2 << 20,
        1..8 => 200 << 10,
        _ => 5,
    };
    let files: Vec<File> = names
        .iter()
        .enumerate()
        .map(|(i, n)| (n.as_str(), size(i), 1, 0))
        .collect();
    let mut s = Stage::new();
    s.f.motion = false;
    s.show(r"C:\work", &files);
    s.group(Some(By::Size));
    for shape in [Shape::Details, Shape::Icons(48), Shape::Icons(96)] {
        s.f.act(Deed::Look(shape));
        s.f.lay();
        for folded in 0..8 {
            let f = s.f.panes_mut()[0].folder.as_mut().unwrap();
            let groups: Vec<usize> = (0..f.groups.as_ref().unwrap().heads.len()).collect();
            let there = groups.into_iter().filter(|of| f.place_among(*of).is_some());
            let there: Vec<usize> = there.collect();
            for (k, of) in there.into_iter().enumerate() {
                f.fold(of, folded >> k & 1 == 1)
            }
            try_every_place(&mut s, shape)
        }
    }
}
fn try_every_place(s: &mut Stage, shape: Shape) {
    let g = s.f.grid(0);
    let list = s.f.layout.panes[0].list;
    let most = s.f.pane().folder.as_ref().unwrap().most(&g, list.h);
    for step in 0..12 {
        let top = most * step as f64 / 11.;
        s.f.panes_mut()[0].folder.as_mut().unwrap().top = top;
        s.f.lay();
        let f = s.f.pane().folder.as_ref().unwrap();
        let l = &s.f.layout.panes[0];
        let in_sight = |r: Rect| r.foot() > list.y + 0.01 && r.y < list.foot() - 0.01;
        let places: Vec<Rect> = (0..f.rows.len()).map(|row| s.f.place(0, row)).collect();
        for (row, at) in places.iter().enumerate() {
            assert_eq!(
                l.rows.contains(&row),
                in_sight(*at),
                "{shape:?} {row} {top}"
            );
            // Its middle is its own.
            let point = (
                at.x + at.w / 2. - list.x,
                (at.mid() - list.y) as f64 + f.top,
            );
            assert_eq!(f.at(&g, point), Some(row));
            assert_eq!(f.near(&g, point), row);
            // No heading lies over it.
            let over = |h: &Heading| h.at.y < at.foot() - 0.01 && h.at.foot() > at.y + 0.01;
            assert!(!l.headings.iter().any(over), "{shape:?} {row} {top}")
        }
        // On a heading is no file, and a rectangle there touches none.
        for h in &l.headings {
            assert!(in_sight(h.at) && h.at.h == HEADING);
            let y = (h.at.mid() - list.y) as f64 + f.top;
            assert_eq!(f.at(&g, (60., y)), None);
            let touched = f.touched(&g, (0., list.w), (y - 2., y + 2.));
            assert!(touched.is_empty(), "{shape:?} {h:?} {touched:?}")
        }
        // A rectangle over all that is in sight touches just that.
        let foot = f.top + list.h as f64;
        let touched = f.touched(&g, (0., list.w), (f.top, foot));
        let touched: Vec<usize> = touched.into_iter().flatten().collect();
        let seen: Vec<usize> = l.rows.clone().collect();
        let gap = g.gap as f64;
        let edge = |row: &usize| {
            let y = f.place(&g, *row).1;
            y + g.high as f64 - gap <= f.top || y + gap >= foot
        };
        let missed: Vec<_> = seen.iter().filter(|r| !touched.contains(r)).collect();
        assert!(missed.into_iter().all(edge), "{shape:?} {top}");
        assert!(touched.iter().all(|r| seen.contains(r)))
    }
}
#[test]
fn a_heading_comes_into_sight_with_its_first_file() {
    let names = many(400);
    let files: Vec<File> = names
        .iter()
        .enumerate()
        .map(|(i, n)| (n.as_str(), if i < 200 { 2 << 20 } else { 5 }, 1, 0))
        .collect();
    let mut s = Stage::new();
    s.f.motion = false;
    s.show(r"C:\work", &files);
    s.group(Some(By::Size));
    s.key(Key::End, NONE);
    s.f.reach_row(0, 200, crate::Reach::Only);
    s.f.lay();
    let list = s.f.layout.panes[0].list;
    let seen = |s: &Stage| {
        let whole = |h: &&Heading| h.at.y >= list.y - 0.1 && h.at.foot() <= list.foot() + 0.1;
        s.heads().iter().find(whole).map(|h| h.name.clone())
    };
    assert_eq!(seen(&s).as_deref(), Some("Under 100 KB"));
    // The keys bring one from below as well.
    s.f.reach_row(0, 199, crate::Reach::Only);
    s.f.panes_mut()[0].folder.as_mut().unwrap().top = 0.;
    s.f.lay();
    s.key(Key::Down, NONE);
    assert_eq!(seen(&s).as_deref(), Some("Under 100 KB"));
    // A long group that folds leaves its heading where it was.
    let y = s.heads()[0].at.y;
    s.key(Key::Left, NONE);
    let now = s.heads().last().unwrap();
    assert!(now.folded && now.at.y >= y);
    // And folding the one above takes the view to where there is something.
    s.press(s.mark("Under 100 KB"));
    s.f.reach_list(
        Spot::Group(0, s.f.pane().folder.as_ref().unwrap().spans[0].of),
        false,
    );
    s.f.lay();
    assert_eq!(s.heads().len(), 2)
}
#[test]
fn the_list_of_views_groups_as_well() {
    let mut s = Stage::new();
    s.show(r"C:\work", &SIZED);
    s.press(Spot::View);
    let a = s.f.address.as_ref().unwrap();
    let on: Vec<bool> = a.choices.iter().map(|c| s.f.is_on(c)).collect();
    // Details, and no groups.
    assert_eq!(on.len(), 9);
    assert_eq!(on.iter().filter(|on| **on).count(), 2);
    assert!(on[5]);
    s.press(Spot::Choice(8));
    assert_eq!(s.heads().len(), 4);
    // It is remembered with the folder, like its columns.
    let views = s.f.shared.borrow_mut().views.of(Path::new(r"C:\work"));
    assert_eq!(views.sort.group, Some(By::Size));
    // All of it is there in the lowest window as well.
    s.f.size = (480., 320.);
    s.f.lay();
    s.press(Spot::View);
    let last = s.f.control(Spot::Choice(8)).unwrap().at;
    assert!(last.foot() < 320. && last.h >= 20.);
    s.press(Spot::Choice(5));
    assert!(s.heads().is_empty())
}
#[test]
fn a_reader_chooses_and_folds_a_group() {
    let mut s = by_size();
    let Spot::Group(_, of) = s.head("Under 100 KB") else {
        return;
    };
    s.f.reach_group(0, of, true);
    assert_eq!(s.chosen(), ["b.txt", "c.png"]);
    let folders = s.head("Folders");
    let Spot::Group(_, first) = folders else {
        return;
    };
    s.f.reach_group(0, first, true);
    assert_eq!(s.chosen().len(), 3);
    s.f.reach_group(0, of, false);
    assert_eq!(s.chosen(), ["Folder"]);
    // To bring the keyboard there changes nothing.
    s.f.reach(s.head("Empty"));
    assert_eq!((&*s.on(), s.chosen().len()), ("[Empty, 1 item]", 1));
    s.f.reach_list(folders, false);
    s.f.lay();
    assert_eq!((s.names().len(), s.chosen().len()), (4, 0));
    // One that is not there any more is nobody's.
    s.f.reach_group(3, of, true);
    s.f.reach_group(0, 77, true);
    s.f.reach_list(Spot::Group(0, 77), false);
    assert_eq!(s.names().len(), 4)
}
/// How long a folder of a million takes with groups: to put together, to
/// fold, and for a picture's worth of places.
#[test]
#[ignore = "Prints figures"]
fn time_of_a_million_in_groups() {
    let names = many(1_000_000);
    let files: Vec<File> = names
        .iter()
        .enumerate()
        .map(|(i, n)| (n.as_str(), (i as u64 * 7919) % (3 << 20), 1, 0))
        .collect();
    let mut s = Stage::new();
    s.f.motion = false;
    s.show(r"C:\work", &files);
    let timed = |what: &str, s: &mut Stage, act: &dyn Fn(&mut Stage)| {
        let began = std::time::Instant::now();
        act(s);
        println!("{what}: {:.2} ms", began.elapsed().as_secs_f64() * 1e3)
    };
    timed("grouped, with the order itself", &mut s, &|s| {
        s.group(Some(By::Size))
    });
    let end = s.f.pane().folder.as_ref().unwrap().most(&s.f.grid(0), 600.);
    timed("a thousand places in it", &mut s, &|s| {
        for i in 0..1000 {
            let f = s.f.panes_mut()[0].folder.as_mut().unwrap();
            f.top = end * i as f64 / 1000.;
            s.f.lay()
        }
        s.f.panes_mut()[0].folder.as_mut().unwrap().top = 0.;
        s.f.lay()
    });
    timed("one folded", &mut s, &|s| {
        let of = s.heads()[0].of;
        s.f.turn_group(0, of);
        s.f.lay()
    });
    timed("chosen with its heading", &mut s, &|s| {
        let of = s.heads()[0].of;
        s.f.press_group(0, of, NONE);
        s.f.lay()
    });
}
