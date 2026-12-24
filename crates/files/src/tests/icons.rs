//! The same window with its files as icons: whatever the list can do, the
//! grid does as well.
use super::*;

const BOTH: Mods = Mods {
    shift: true,
    ..CTRL
};
fn across(s: &Stage) -> usize {
    s.f.grid(s.f.at_pane()).across
}
fn top(s: &Stage) -> f64 {
    s.f.pane().folder.as_ref().unwrap().top
}
fn cursor(s: &Stage) -> usize {
    let f = s.f.pane().folder.as_ref().unwrap();
    f.cursor_row().unwrap()
}
fn in_icons(n: usize) -> Stage {
    let mut s = Stage::new();
    let names = many(n);
    s.show(r"C:\work", &of(&names));
    s.key(Key::Letter('2'), BOTH);
    assert_eq!(s.f.pane().shape, Shape::Icons(96));
    s
}

#[test]
fn the_keys_of_explorer_change_the_look_of_a_folder() {
    let mut s = Stage::new();
    s.show(r"C:\work", &FEW);
    for (key, shape) in [
        ('1', Shape::Icons(256)),
        ('2', Shape::Icons(96)),
        ('3', Shape::Icons(48)),
        ('4', Shape::Icons(32)),
        ('6', Shape::Details),
    ] {
        s.key(Key::Letter(key), BOTH);
        assert_eq!(s.f.pane().shape, shape, "{key}");
        assert_eq!(s.f.grid(0).is_list(), shape == Shape::Details)
    }
    // What is chosen stays so, and a folder below looks the same.
    s.text("b");
    s.key(Key::Letter('1'), BOTH);
    assert_eq!(s.chosen(), ["b.txt"]);
    s.show(r"C:\work\Folder", &FEW);
    assert_eq!(s.f.pane().shape, Shape::Icons(256));
    // The way back leads to what was there, as it was then.
    s.key(Key::Letter('6'), BOTH);
    s.key(Key::Left, ALT);
    s.answer(&FEW);
    assert_eq!(s.chosen(), ["b.txt"])
}
#[test]
fn the_arrows_go_all_four_ways_and_take_files_along() {
    let mut s = in_icons(200);
    let n = across(&s);
    assert!(n > 3);
    s.key(Key::Home, NONE);
    s.key(Key::Right, NONE);
    s.key(Key::Down, NONE);
    assert_eq!(cursor(&s), n + 1);
    s.key(Key::Left, NONE);
    s.key(Key::Left, NONE);
    // Past the edge it goes on in the line before.
    assert_eq!(cursor(&s), n - 1);
    s.key(Key::Down, SHIFT);
    assert_eq!(s.chosen().len(), n + 1);
    s.key(Key::Up, SHIFT);
    assert_eq!(s.chosen().len(), 1);
    // The keyboard can go on without the choice, and add to it.
    s.key(Key::Right, CTRL);
    s.key(Key::Right, CTRL);
    assert_eq!((s.chosen().len(), cursor(&s)), (1, n + 1));
    s.key(Key::Space, CTRL);
    assert_eq!(s.chosen().len(), 2);
    // The last line is not full. Down from above its end leads to its last.
    s.key(Key::End, NONE);
    assert_eq!(cursor(&s), 199);
    let l = &s.f.layout.panes[0];
    assert!(l.rows.contains(&199));
    s.key(Key::PageUp, NONE);
    assert!(cursor(&s) < 199 && cursor(&s) % n == 199 % n);
    s.key(Key::Home, SHIFT);
    assert_eq!(top(&s), 0.)
}
#[test]
fn a_name_is_found_by_typing_and_a_filter_closes_the_ranks() {
    let mut s = in_icons(500);
    s.text("file 00321");
    assert_eq!(s.chosen(), ["file 00321.txt"]);
    assert!(s.f.layout.panes[0].rows.contains(&321));
    s.key(Key::Letter('F'), CTRL);
    s.text("0032");
    // 32 itself and ten more, all of them in the first lines.
    assert_eq!((s.names().len(), top(&s)), (11, 0.));
    s.key(Key::Escape, NONE);
    // The one that was chosen is where the eye is again.
    assert!(s.f.layout.panes[0].rows.contains(&321))
}
#[test]
fn the_pointer_takes_what_its_rectangle_touches() {
    let mut s = in_icons(200);
    let n = across(&s);
    s.click(s.row(1, false), NONE);
    s.click(s.row(3, false), CTRL);
    assert_eq!(s.chosen().len(), 2);
    s.click(s.row(n + 1, false), SHIFT);
    assert_eq!(s.chosen().len(), n - 1);
    // From the gap before the second to over the third, two lines down.
    let list = s.f.layout.panes[0].list;
    let tile = |s: &Stage, row| s.f.place(0, row);
    let (from, to) = (tile(&s, 1), tile(&s, n + 2));
    let from = (from.x - 1., list.y + 2.);
    s.f.down(Button::Left, from, 1, NONE);
    s.f.moved((to.x + 10., to.y + 10.), NONE);
    assert_eq!(s.chosen().len(), 4);
    let of_both = ["file 00001.txt", "file 00002.txt"];
    assert_eq!(s.chosen()[..2], of_both);
    // Back again it lets go of what it no longer touches.
    s.f.moved((from.0 + 20., from.1 + 20.), NONE);
    assert_eq!(s.chosen(), ["file 00001.txt"]);
    // With Ctrl it adds to what was there.
    s.f.up(Button::Left, from, NONE);
    let (a, b) = (tile(&s, n + 1), tile(&s, n + 2));
    let from = (a.x - 1., a.y - 1.);
    s.f.down(Button::Left, from, 1, CTRL);
    s.f.moved((b.x + 10., b.y + 10.), CTRL);
    assert_eq!(s.chosen().len(), 3);
    // Held below the window it takes the lines along.
    s.f.moved((b.x + 10., 900.), CTRL);
    for _ in 0..60 {
        s.f.lay();
        s.f.step(1. / 60.);
    }
    assert!(top(&s) > 300.);
    s.f.up(Button::Left, (b.x, 900.), CTRL);
    assert!(s.f.band().is_none())
}
#[test]
fn a_rectangle_from_beside_the_grid_can_choose_nothing() {
    let mut s = in_icons(4);
    s.key(Key::Letter('A'), CTRL);
    let list = s.f.layout.panes[0].list;
    let from = (list.right() - 20., list.foot() - 20.);
    s.f.down(Button::Left, from, 1, NONE);
    s.f.moved((from.0 - 60., from.1 - 60.), NONE);
    assert!(s.f.band().is_some() && s.chosen().is_empty())
}
#[test]
fn the_wheel_with_ctrl_changes_the_size_around_what_is_seen() {
    let mut s = in_icons(5000);
    s.text("file 02500");
    s.f.pointer = Some((600., 400.));
    let shape = |s: &Stage| s.f.pane().shape;
    // A touchpad gives parts of a notch. They add up.
    s.f.wheel(-0.4, 3., CTRL);
    assert_eq!(shape(&s), Shape::Icons(96));
    for _ in 0..3 {
        s.f.wheel(-0.4, 3., CTRL);
        s.f.lay()
    }
    assert_eq!(shape(&s), Shape::Icons(128));
    for _ in 0..12 {
        s.f.wheel(-1., 3., CTRL);
        s.f.lay();
        assert!(s.f.layout.panes[0].rows.contains(&2500))
    }
    assert_eq!(shape(&s), Shape::Icons(256));
    for _ in 0..12 {
        s.f.wheel(1., 3., CTRL);
        s.f.lay();
        assert!(s.f.layout.panes[0].rows.contains(&2500))
    }
    assert_eq!(shape(&s), Shape::Icons(32));
    // Without it, the same wheel scrolls.
    let was = top(&s);
    s.f.wheel(-1., 3., NONE);
    while s.f.step(1. / 144.) {}
    assert_ne!(top(&s), was)
}
#[test]
fn the_button_lists_the_looks_and_says_which_is_on() {
    let mut s = in_icons(20);
    s.press(Spot::View);
    let looks = [
        "Details",
        "Small icons",
        "Medium icons",
        "Large icons",
        "Extra large icons",
    ];
    assert_eq!(listed(&s).0[..5], looks.map(String::from));
    let on = |s: &Stage| -> Vec<bool> {
        let choices = s.f.address.as_ref().unwrap().choices.iter();
        choices.map(|c| s.f.is_on(c)).collect()
    };
    assert_eq!(on(&s)[..5], [false, false, false, true, false]);
    // One is chosen, and the list is done.
    s.press(Spot::Choice(1));
    assert_eq!(s.f.pane().shape, Shape::Icons(32));
    assert!(s.f.address.is_none());
    s.press(Spot::View);
    assert_eq!(on(&s)[..5], [false, true, false, false, false]);
    s.press(Spot::View);
    assert!(s.f.address.is_none());
    // In the header's place there is nothing to press.
    let columns = |s: &Stage| {
        let l = s.f.layout.controls.iter();
        l.filter(|c| matches!(c.spot, Spot::Column(..))).count()
    };
    assert_eq!(columns(&s), 0);
    s.key(Key::Letter('6'), BOTH);
    assert!(columns(&s) > 2)
}
#[test]
fn a_million_files_have_places_only_where_they_are_seen() {
    let mut s = in_icons(1_000_000);
    s.key(Key::End, NONE);
    let l = &s.f.layout.panes[0];
    assert_eq!(l.rows.len(), l.tiles.len());
    assert!(l.rows.contains(&999_999) && l.rows.len() < 200);
    // They stand where a press on them finds them.
    let row = l.rows.end - 3;
    s.click(s.row(row, false), NONE);
    assert_eq!(cursor(&s), row)
}
#[test]
fn two_panes_have_a_look_each() {
    let mut s = in_icons(50);
    s.f.act(Deed::Split);
    let names = many(50);
    s.answer(&of(&names));
    s.key(Key::Letter('6'), BOTH);
    let looks = |s: &Stage| -> Vec<Shape> { s.f.panes().iter().map(|p| p.shape).collect() };
    let mut both = looks(&s);
    both.sort_by_key(|l| l.written());
    assert_eq!(both, [Shape::Details, Shape::Icons(96)]);
    lies_apart(false)
}
#[test]
fn icons_never_lie_on_one_another() {
    let mut s = in_icons(300);
    for (_, shape) in [32, 48, 64, 96, 128, 192, 256]
        .map(Shape::Icons)
        .iter()
        .enumerate()
    {
        s.f.act(Deed::Look(*shape));
        for (wide, scale) in [(1180., 1.), (480., 1.5), (2560., 2.), (733., 1.25)] {
            s.f.size.0 = wide;
            s.f.scale = scale;
            s.f.lay();
            let l = &s.f.layout.panes[0];
            for (i, a) in l.tiles.iter().enumerate() {
                assert!(a.at.x >= l.list.x && a.at.right() <= l.list.right() + 0.1);
                assert!(a.picture.y >= a.at.y && a.picture.right() <= a.at.right() + 0.1);
                assert!(a.words.foot() <= a.at.foot() + 0.1);
                for b in &l.tiles[i + 1..] {
                    let apart = a.at.right() <= b.at.x + 0.1 || a.at.foot() <= b.at.y + 0.1;
                    assert!(apart, "{shape:?} {wide}")
                }
            }
        }
    }
}
