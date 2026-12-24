//! The window's menu and the guest together: what comes from there, where it
//! stands, and what a press on it does.
use super::*;
use crate::files::guest::tests::{start_on, Odd, GOOD, HANGS_WHEN_ASKED, TYPE};
use model::{words, Stand};

/// The desktop of [`on_stage`].
const DESK: &str = "SableFilesTests";
fn join() {
    manager(|m| m.join_guest(start_on(DESK), None));
}
/// The rows that have a name, with their upper edge.
fn places() -> Vec<(String, f32)> {
    manager(|m| {
        let menu = &m.menus.open.as_ref().unwrap().menu;
        let named = menu.rows.iter().enumerate();
        let named = named.filter(|(_, r)| !r.name.is_empty());
        named
            .map(|(i, r)| (r.name.to_string(), menu.top(i)))
            .collect()
    })
    .unwrap()
}
fn stands(name: &str, stand: Stand) -> bool {
    until(9000, |m| {
        let rows = m.menus.open.as_ref().map(|o| &o.menu.rows);
        rows.is_some_and(|r| r.iter().any(|r| r.name == name && r.stand == stand))
    })
}
fn all_answered(m: &mut Manager) -> bool {
    let open = m.menus.open.as_ref();
    open.is_some_and(|o| o.menu.asked == model::Asked::Done)
}
fn noted(at: &Path) -> String {
    assert!(until(9000, |_| std::fs::read(at).is_ok_and(|b| !b.is_empty())));
    let text = std::fs::read_to_string(at).unwrap();
    std::fs::remove_file(at).unwrap();
    text.trim().into()
}

#[test]
fn what_others_add_comes_into_the_room_that_was_kept() {
    let _odd = Odd::new(&[GOOD]);
    on_stage(|| {
        let dir = few("menu-others");
        let notes = std::env::temp_dir().join(format!("sable-notes-{}", std::process::id()));
        std::env::set_var("SABLE_ODD_MENU", &notes);
        for name in ["y", "z"] {
            dir.file(&format!("{name}{TYPE}"));
        }
        let hwnd = open(&dir.0, Preferences::default());
        join();
        assert!(until(5000, is_there));
        let at = manager(|m| row(m, 4)).unwrap();
        // Our rows are there at once, and nobody has been asked before.
        right_click(hwnd, at);
        assert!(until(2000, is_open));
        let before = places();
        let named = |all: &[(String, f32)], name: &str| all.iter().any(|a| a.0 == name);
        assert!(named(&before, words::MORE) && named(&before, words::PROPERTIES));
        assert!(!named(&before, "Odd: second"));
        assert!(until(9000, all_answered));
        let after = places();
        assert!(named(&after, "Odd: second"));
        assert_eq!(after[..before.len()], before[..], "something moved");
        settle(400);
        press("Odd: second");
        assert!(until(2000, is_shut));
        assert_eq!(noted(&notes), "chosen 1 of 1");
        // The next time they stand there with the first picture.
        right_click(hwnd, at);
        assert!(until(2000, is_open));
        let again = places();
        assert_eq!(again, after);
        assert!(until(9000, all_answered));
        assert!(stands("Odd: second", Stand::Ready));
        assert_eq!(places(), after, "something moved");
        // Closed without a choice: nothing is done.
        key(sheet(), VK_ESCAPE);
        assert!(until(2000, is_shut));
        // The empty space of a folder is another kind of thing.
        let blank = manager(|m| {
            let f = &m.windows[0].files;
            let l = f.layout.panes[0].list;
            let at = ((l.x + 60.) * f.scale, (l.foot() - 20.) * f.scale);
            (at.0 as i32, at.1 as i32)
        });
        right_click(hwnd, blank.unwrap());
        assert!(until(2000, is_open));
        assert!(!named(&places(), "Odd: second"));
        leave()
    })
}
/// A press on a row that has not been confirmed waits for its program, and
/// one that hangs has a row that asks it again.
#[test]
fn one_that_hangs_is_named_in_the_menu() {
    let _odd = Odd::new(&[GOOD, HANGS_WHEN_ASKED]);
    on_stage(|| {
        let dir = few("menu-hangs");
        dir.file(&format!("z{TYPE}"));
        let hwnd = open(&dir.0, Preferences::default());
        join();
        assert!(until(5000, is_there));
        let at = manager(|m| row(m, 4)).unwrap();
        right_click(hwnd, at);
        assert!(until(2000, is_open));
        // The other one can be used long before.
        assert!(until(3000, |m| {
            let rows = &m.menus.open.as_ref().unwrap().menu.rows;
            rows.iter()
                .any(|r| r.name == "Odd: second" && r.stand == Stand::Ready)
        }));
        let left = words::left_out("Odd 3");
        assert!(stands(&left, Stand::Ready));
        settle(400);
        press(&left);
        // The menu stays, and it is asked once more.
        assert!(until(1000, |m| {
            let rows = &m.menus.open.as_ref().unwrap().menu.rows;
            rows.iter().all(|r| r.name != left)
        }));
        assert!(stands("Odd: second", Stand::Ready));
        assert!(stands(&left, Stand::Ready));
        key(sheet(), VK_ESCAPE);
        assert!(until(2000, is_shut));
        leave()
    })
}
/// The menu with what is installed on this PC, on files of the test's own.
/// Nothing in it is chosen.
#[test]
#[ignore = "Writes pictures to the folder in SABLE_REVIEW"]
fn look_at_the_menu_with_what_others_add() {
    let Ok(dir) = std::env::var("SABLE_REVIEW") else {
        return;
    };
    let _odd = Odd::new(&[GOOD, HANGS_WHEN_ASKED]);
    on_stage(|| {
        let files = few("menu-real-others");
        files.file(&format!("z{TYPE}"));
        for (name, light) in [("dark", false), ("light", true)] {
            let prefs = Preferences {
                material: if light {
                    Material::LightLiquidGlass
                } else {
                    Material::LiquidGlass
                },
                ..Default::default()
            };
            let hwnd = open(&files.0, prefs);
            join();
            assert!(until(5000, is_there));
            record();
            for (what, at, late) in [("folder", 0, 2500), ("picture", 3, 1500), ("odd", 4, 6500)] {
                right_click(hwnd, manager(|m| row(m, at)).unwrap());
                assert!(until(2000, is_open));
                let take = |when: &str| {
                    let image = photograph(sheet());
                    let path = format!("others-{name}-{what}-{when}.png");
                    let path = Path::new(&dir).join(path);
                    std::fs::write(path, encode_png(&image).unwrap()).unwrap()
                };
                settle(20);
                take("first");
                settle(late);
                take("then");
                key(sheet(), VK_ESCAPE);
                assert!(until(2000, is_shut))
            }
            leave()
        }
    })
}
