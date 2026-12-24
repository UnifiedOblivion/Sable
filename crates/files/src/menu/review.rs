//! Pictures of the menu to look at, in every style, on a drawn desktop.
use super::*;
use crate::{
    review::{desktop, project, stage, Look, LOOKS},
    tests::*,
    Spot, Want,
};
use render::{Canvas, Preferences, SurfaceId};
use std::path::Path;

fn skin(l: &Look) -> MenuSkin {
    let prefs = Preferences {
        interface_style: l.style,
        material: l.material,
        ..Default::default()
    };
    let look = prefs.look(SurfaceId::Popups);
    MenuSkin::of(look, l.theme.is_none(), &prefs, l.theme, false)
}
/// An icon as another program would send one.
fn icon(hue: u32) -> Option<Arc<Image>> {
    let mut pixels = vec![];
    for y in 0..32i32 {
        for x in 0..32i32 {
            let on = (3..29).contains(&x) && (3..29).contains(&y);
            let mark = (x - 16).abs() + (y - 16).abs() < 8;
            let n = if mark { 0xffffff } else { hue };
            let a = if on { 255 } else { 0 };
            let part = |s: u32| if on { (n >> s) as u8 } else { 0 };
            pixels.extend([part(0), part(8), part(16), a])
        }
    }
    Some(Arc::new(Image {
        width: 32,
        height: 32,
        pixels,
    }))
}
fn theirs() -> Vec<Their> {
    let one = |id, name: &str, hue| Their {
        id,
        name: name.into(),
        icon: icon(hue),
        ..Default::default()
    };
    vec![
        Their {
            more: vec![
                one(5, "Add to archive…", 0x2c8f5a),
                one(6, "Add to “notes.zip”", 0x2c8f5a),
                Their {
                    off: true,
                    group: true,
                    ..one(7, "Test archive", 0x2c8f5a)
                },
            ],
            ..one(1, "Zipper", 0x2c8f5a)
        },
        one(2, "Scan with Guard", 0x2f6fd6),
        Their {
            on: Some(true),
            icon: None,
            ..one(3, "Keep on this device", 0)
        },
        // Right to left, and longer than there is room for.
        one(4, "שיתוף הקובץ עם אנשים אחרים בצוות של הפרויקט", 0xc25a2e),
    ]
}
/// The menus a person meets, side by side.
fn menus(scale: f32) -> Vec<Menu> {
    let mut s = stage(scale);
    s.f.can = Can {
        copy: true,
        change: true,
        rename: true,
        bin: true,
        paste: true,
        guest: true,
    };
    s.show(r"C:\Users\one\Projects\Sable", &project());
    s.f.open_tab(Path::new(r"C:\Users\one\Downloads"), true);
    s.f.wants();
    let ask = |s: &mut Stage, row: Option<usize>, last: Vec<Their>| {
        match row {
            Some(row) => s.click(s.row(row, false), NONE),
            None => s.key(Key::Escape, NONE),
        }
        s.f.wants();
        s.key(Key::Menu, NONE);
        let Some(Want::Menu(wish)) = s.f.wants().pop() else {
            panic!("no menu")
        };
        let wish = Wish {
            keys: false,
            ..wish
        };
        Menu::new(&s.f, wish, Some(last).filter(|l| !l.is_empty()))
    };
    // A file, answered, the pointer on a row of ours.
    let mut file = ask(&mut s, Some(9), vec![]);
    file.answer(theirs(), vec![]);
    file.choose(Some(3));
    // A folder, with one that did not answer, and a row that asks again.
    let mut folder = ask(&mut s, Some(2), theirs());
    folder.answer(theirs()[..2].to_vec(), vec!["Odd Tools".into()]);
    let last = folder
        .rows
        .iter()
        .position(|r| r.twice)
        .expect("a row that destroys");
    folder.take(last);
    // The empty space, others remembered and not yet heard of.
    let mut space = ask(&mut s, None, theirs());
    space.choose(Some(1));
    // Nothing known yet, and it takes long.
    let mut first = ask(&mut s, Some(9), vec![]);
    first.now += 1.;
    first.choose(Some(1));
    // Typed.
    let mut typed = ask(&mut s, Some(9), vec![]);
    typed.answer(theirs(), vec![]);
    "a".chars().for_each(|c| drop(typed.letter(c)));
    // The pages.
    let mut with = ask(&mut s, Some(9), vec![]);
    with.answer_with(
        [
            ("Notepad", 0x3b82d6),
            ("Sublime Text", 0xe08a2c),
            ("Word", 0x2b5fb8),
        ]
        .into_iter()
        .enumerate()
        .map(|(i, (name, hue))| With {
            id: i as u32,
            name: name.into(),
            icon: icon(hue),
            usual: i == 0,
        })
        .collect(),
    );
    with.take(1);
    with.choose(Some(2));
    let mut sort = ask(&mut s, None, vec![]);
    sort.take(0);
    sort.choose(Some(2));
    let mut within = ask(&mut s, Some(9), vec![]);
    within.answer(theirs(), vec![]);
    within.turn(Some(Page::Theirs(vec!["Zipper".into()])));
    // A place and a tab.
    let on = |s: &Stage, on| {
        let wish = Wish {
            on,
            at: Rect::default(),
            keys: false,
            whole: false,
            asks: None,
        };
        Menu::new(&s.f, wish, Some(theirs()[1..2].to_vec()))
    };
    let mut place = on(&s, On::Place(s.f.leads_to(Spot::Pin(1)).unwrap()));
    place.answer(theirs()[1..2].to_vec(), vec![]);
    place.choose(Some(0));
    let mut tab = on(&s, On::Tab(1, r"C:\Users\one\Downloads".into()));
    tab.choose(Some(4));
    // On a low display it ends with it, and is scrolled.
    let mut low = ask(&mut s, Some(9), vec![]);
    low.answer(theirs(), vec![]);
    low.set_room(260.);
    low.wheel(2.);
    low.choose(Some(5));
    // In the bin: something in it, and all of it.
    s.f.show(&platform_win::listing::Place::Bin.path(), vec![]);
    s.answer_bin(&[(r"C:\Users\one\Projects\old plan.txt", 1200, 30, 0)]);
    let mut binned = ask(&mut s, Some(0), vec![]);
    binned.choose(Some(0));
    let mut bin = ask(&mut s, None, vec![]);
    bin.choose(Some(2));
    vec![
        file, folder, space, first, typed, with, sort, within, place, tab, low, binned, bin,
    ]
}
fn sheet(l: &Look, scale: f32) {
    let Some(dir) = std::env::var_os("SABLE_REVIEW") else {
        return;
    };
    let mut all = menus(scale);
    let s = skin(l);
    all.iter_mut().for_each(|m| {
        m.update(1., s.how, true);
    });
    let (r, _) = render::headless(8, 8).unwrap();
    r.set_theme(l.theme);
    // In columns, each menu below the one before.
    const GAP: f32 = 24.;
    const HIGH: f32 = 700.;
    let mut places = vec![];
    let (mut x, mut y) = (GAP, GAP);
    for m in &all {
        if y > GAP && y + m.height() > HIGH {
            (x, y) = (x + WIDTH + GAP, GAP)
        }
        places.push((x, y));
        y += m.height() + GAP
    }
    let (w, h) = (x + WIDTH + GAP, HIGH + GAP);
    let behind = desktop((w * scale) as usize, (h * scale) as usize, s.skin);
    let draw = |c: &Canvas| {
        c.image(&behind, 0., 0., w, h);
        for (m, (x, y)) in all.iter().zip(&places) {
            c.local(*x, *y, 1., || m.draw(c, &s))
        }
    };
    let image = r.snapshot(w, h, scale, draw).unwrap();
    let name = format!("menu-{}-{}.png", l.name, (scale * 100.) as u32);
    let png = render::encode_png(&image).unwrap();
    std::fs::write(Path::new(&dir).join(name), png).unwrap()
}
macro_rules! looks {
    ($($name:ident: $i:expr),*) => {$(
        #[test]
        #[ignore = "Writes pictures to the folder in SABLE_REVIEW"]
        fn $name() {
            for scale in [1., 1.25, 1.5, 2.] {
                sheet(&LOOKS[$i], scale)
            }
        }
    )*};
}
// Each on a thread of its own.
looks! {
    menu_sable_glass: 0, menu_sable_dark: 1, menu_sable_light: 2, menu_dither: 3,
    menu_dither_light: 4, menu_focus: 5, menu_focus_light: 6, menu_sable_solid: 7,
    menu_sable_graphite: 8, menu_night: 9, menu_desert: 10
}
