//! The window's menu and the guest together: what comes from there, where it
//! stands, and what a press on it does.
use super::*;
use crate::files::guest::tests::{
    errands::{close, titled},
    start_on,
    whole::{gone, Popup},
    Odd, GOOD, HANGS_WHEN_ASKED, TYPE,
};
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
    // Five seconds are the limit of one that hangs. On a PC that is busy the
    // guest takes some more to come up, and may ask them one by one.
    until(25_000, |m| {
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
fn shown(m: &mut Manager) -> bool {
    m.menus.others.whole.is_some()
}
fn edges(hwnd: HWND) -> RECT {
    let mut at = RECT::default();
    unsafe { GetWindowRect(hwnd, &mut at) }.unwrap();
    at
}
/// "More options" puts Windows' own menu in the place of ours, and what
/// Files can do itself is done by Files.
#[test]
fn more_options_is_windows_menu_in_the_same_place() {
    let _odd = Odd::new(&[GOOD]);
    on_stage(|| {
        let dir = few("menu-more");
        let notes = std::env::temp_dir().join(format!("sable-more-{}", std::process::id()));
        std::env::set_var("SABLE_ODD_MENU", &notes);
        dir.file(&format!("z{TYPE}"));
        let hwnd = open(&dir.0, Preferences::default());
        join();
        let done = record();
        assert!(until(5000, is_there));
        right_click(hwnd, manager(|m| row(m, 4)).unwrap());
        assert!(until(2000, is_open) && until(9000, all_answered));
        settle(400);
        let ours = manager(|m| m.menus.open.as_ref().unwrap().corner).unwrap();
        press(words::MORE);
        assert!(until(2000, is_shut));
        let menu = Popup::wait();
        let at = edges(menu.hwnd);
        let far = (at.left - ours.0).abs().max((at.top - ours.1).abs());
        assert!(far <= 12, "{at:?} is not at {ours:?}");
        menu.choose("Odd: second");
        assert_eq!(noted(&notes), "chosen 1 of 1");
        assert!(until(3000, |m| !shown(m)));
        // Shift and a right click lead there at once, and "Open" is Files'.
        // Whether Shift is held is not in a message, so the wish is made here.
        right_click(hwnd, manager(|m| row(m, 0)).unwrap());
        assert!(until(2000, is_open));
        manager(|m| {
            let mut wish = m.menus.open.as_ref().unwrap().menu.wish.clone();
            wish.whole = true;
            m.open_menu(hwnd, wish)
        });
        assert!(manager(is_shut).unwrap());
        let menu = Popup::wait();
        for ours in ["Cut", "Copy", "Rename", "Delete"] {
            assert!(
                menu.names().iter().any(|n| n == ours),
                "{ours} is not there"
            )
        }
        menu.choose("Open");
        let inside = dir.0.join("Folder");
        assert!(until(5000, |m| {
            let folder = m.windows[0].files.pane().folder.as_ref();
            folder.is_some_and(|f| f.path == inside)
        }));
        assert!(manager(|m| !shown(m)).unwrap());
        assert!(done.borrow().is_empty());
        leave()
    })
}
/// UI Automation itself, as Narrator uses it, on Windows' own menu.
#[test]
#[ignore = "needs a desktop session"]
fn a_screen_reader_reads_windows_menu() {
    use windows::{Win32::System::Variant::VARIANT, Win32::UI::Accessibility::*};
    let _odd = Odd::new(&[GOOD]);
    on_stage(|| {
        let dir = few("menu-more-reader");
        dir.file(&format!("z{TYPE}"));
        let hwnd = open(&dir.0, Preferences::default());
        join();
        assert!(until(5000, is_there));
        right_click(hwnd, manager(|m| row(m, 4)).unwrap());
        assert!(until(2000, is_open));
        settle(400);
        press(words::MORE);
        assert!(until(2000, is_shut));
        let menu = Popup::wait();
        let at = menu.hwnd.0 as isize;
        let names = beside(|| unsafe {
            let uia: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
            let menu = uia.ElementFromHandle(HWND(at as _)).unwrap();
            assert_eq!(menu.CurrentControlType().unwrap(), UIA_MenuControlTypeId);
            let items = VARIANT::from(UIA_MenuItemControlTypeId.0);
            let items = uia
                .CreatePropertyCondition(UIA_ControlTypePropertyId, &items)
                .unwrap();
            let rows = menu.FindAll(TreeScope_Children, &items).unwrap();
            let all = 0..rows.Length().unwrap();
            let name = |i| {
                rows.GetElement(i)
                    .unwrap()
                    .CurrentName()
                    .unwrap()
                    .to_string()
            };
            all.map(name).collect::<Vec<_>>()
        });
        println!("{names:?}");
        assert!(names.iter().any(|n| n.starts_with("Odd: second")));
        menu.press(VK_ESCAPE);
        gone();
        leave()
    })
}
/// Windows' whole menu with what is installed on this PC, on files of the
/// test's own. Nothing in it is chosen.
#[test]
#[ignore = "Writes pictures to the folder in SABLE_REVIEW"]
fn look_at_windows_menu() {
    let Ok(dir) = std::env::var("SABLE_REVIEW") else {
        return;
    };
    let _odd = Odd::new(&[GOOD]);
    on_stage(|| {
        let files = few("menu-whole");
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
            settle(2500);
            for (what, at) in [("folder", 0), ("text", 1), ("picture", 3), ("odd", 4)] {
                for (again, late) in [(false, 400), (true, 400)] {
                    right_click(hwnd, manager(|m| row(m, at)).unwrap());
                    assert!(until(2000, is_open));
                    settle(late);
                    let from = std::time::Instant::now();
                    press(words::MORE);
                    assert!(until(2000, is_shut));
                    let menu = Popup::wait();
                    // The wait itself has 60 ms for the first picture.
                    let took = from.elapsed().as_millis() - 60;
                    println!("{name} {what}: {took} ms");
                    if again {
                        println!("  {:?}", menu.names());
                        let image = photograph(menu.hwnd);
                        let path = Path::new(&dir).join(format!("windows-{name}-{what}.png"));
                        std::fs::write(path, encode_png(&image).unwrap()).unwrap()
                    }
                    menu.press(VK_ESCAPE);
                    gone();
                    assert!(until(2000, |m| !shown(m)))
                }
            }
            leave()
        }
    })
}
/// The programs Windows recommends, and Windows' own properties. No program
/// is started.
#[test]
#[ignore = "Writes pictures to the folder in SABLE_REVIEW"]
fn look_at_open_with_and_properties() {
    let Ok(dir) = std::env::var("SABLE_REVIEW") else {
        return;
    };
    on_stage(|| {
        let files = few("menu-with");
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
            let save = |hwnd: HWND, what: &str| {
                let path = Path::new(&dir).join(format!("with-{name}-{what}.png"));
                std::fs::write(path, encode_png(&photograph(hwnd)).unwrap()).unwrap()
            };
            for (what, at) in [("text", 1), ("picture", 3)] {
                right_click(hwnd, manager(|m| row(m, at)).unwrap());
                assert!(until(2000, is_open));
                settle(1200);
                press(words::OPEN_WITH);
                settle(400);
                save(sheet(), what);
                key(sheet(), VK_ESCAPE);
                key(sheet(), VK_ESCAPE);
                assert!(until(2000, is_shut))
            }
            right_click(hwnd, manager(|m| row(m, 1)).unwrap());
            assert!(until(2000, is_open));
            press(words::PROPERTIES);
            assert!(until(2000, is_shut));
            let it = titled("a.txt");
            settle(500);
            println!("{name}: {:?} of {:?}", edges(it), edges(hwnd));
            save(it, "properties");
            close(it);
            leave()
        }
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
