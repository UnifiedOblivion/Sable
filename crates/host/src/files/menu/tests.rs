//! The menu in its own window, on a desktop that is not shown.
use super::{super::stage::*, *};
use model::{Act, Change, Do};
use std::{cell::RefCell, rc::Rc};
pub mod law;
mod others;

/// Writes down what it is asked for, and does nothing.
struct Recorder(Rc<RefCell<Vec<Change>>>);
impl Hands for Recorder {
    fn can(&self) -> Can {
        Can {
            copy: true,
            change: true,
            rename: true,
            bin: true,
            ..Default::default()
        }
    }
    fn change(&mut self, _: HWND, what: Change) {
        self.0.borrow_mut().push(what)
    }
}
fn record() -> Rc<RefCell<Vec<Change>>> {
    let all = Rc::new(RefCell::new(vec![]));
    manager(|m| m.menus.hands = Box::new(Recorder(all.clone())));
    all
}
fn few(name: &str) -> Scratch {
    let dir = Scratch::new(name);
    std::fs::create_dir(dir.0.join("Folder")).unwrap();
    for name in ["a.txt", "b.txt", "c.png"] {
        dir.file(name);
    }
    dir
}
fn post(hwnd: HWND, msg: u32, w: usize, (x, y): (i32, i32)) {
    let l = (y as u16 as isize) << 16 | x as u16 as isize;
    unsafe { PostMessageW(Some(hwnd), msg, WPARAM(w), LPARAM(l)).unwrap() }
}
fn key(hwnd: HWND, key: VIRTUAL_KEY) {
    for msg in [WM_KEYDOWN, WM_KEYUP] {
        unsafe { PostMessageW(Some(hwnd), msg, WPARAM(key.0 as usize), LPARAM(1)).unwrap() }
    }
}
/// The name of a row of the list, in pixels of its window.
fn row(m: &Manager, i: usize) -> (i32, i32) {
    let f = &m.windows[0].files;
    let l = &f.layout.panes[0];
    // Only the visible rows have measured names. place takes a list index.
    assert!(l.rows.contains(&i), "row {i} is outside {:?}", l.rows);
    let at = (l.names[i - l.rows.start] - 4., f.place(0, i).y + 10.);
    ((at.0 * f.scale) as i32, (at.1 * f.scale) as i32)
}
fn right_click(hwnd: HWND, at: (i32, i32)) {
    post(hwnd, WM_RBUTTONDOWN, 0, at);
    post(hwnd, WM_RBUTTONUP, 0, at)
}
fn names() -> Vec<String> {
    let all = |m: &mut Manager| {
        let rows = &m.menus.open.as_ref().unwrap().menu.rows;
        rows.iter().map(|r| r.name.to_string()).collect()
    };
    manager(all).unwrap()
}
fn sheet() -> HWND {
    manager(|m| m.menus.sheet.as_ref().unwrap().hwnd).unwrap()
}
/// Press the row with this name.
fn press(name: &str) {
    let at = manager(|m| {
        let open = m.menus.open.as_ref().unwrap();
        let i = open.menu.rows.iter().position(|r| r.name == name).unwrap();
        let r = open.menu.row_at(i);
        let k = open.scale;
        (((r.x + 40. + PAD) * k) as i32, ((r.mid() + PAD) * k) as i32)
    });
    let (hwnd, at) = (sheet(), at.unwrap());
    post(hwnd, WM_LBUTTONDOWN, 0, at);
    post(hwnd, WM_LBUTTONUP, 0, at)
}
fn is_open(m: &mut Manager) -> bool {
    m.menus.is_open()
}
fn is_shut(m: &mut Manager) -> bool {
    !m.menus.is_open()
}

#[test]
fn a_right_click_opens_it_and_what_is_pressed_is_done() {
    on_stage(|| {
        let dir = few("menu");
        let hwnd = open(&dir.0, Preferences::default());
        assert!(until(5000, is_there));
        let done = record();
        // Its window is there before anybody asks, and nobody sees it.
        assert!(until(3000, |m| m.menus.sheet.is_some()));
        assert!(!unsafe { IsWindowVisible(sheet()) }.as_bool());
        right_click(hwnd, manager(|m| row(m, 1)).unwrap());
        assert!(until(2000, is_open));
        assert!(unsafe { IsWindowVisible(sheet()) }.as_bool());
        assert_eq!(
            names(),
            [
                "Open",
                "Cut",
                "Copy",
                "Copy as path",
                "Rename",
                "Delete",
                "Delete permanently"
            ]
        );
        let file = dir.0.join("a.txt");
        press("Delete");
        assert!(until(2000, is_shut));
        assert!(!unsafe { IsWindowVisible(sheet()) }.as_bool());
        assert_eq!(done.take(), [Change::Recycle(vec![file.clone()])]);
        // For good only with a second press, and not with a double click.
        right_click(hwnd, manager(|m| row(m, 1)).unwrap());
        assert!(until(2000, is_open));
        press("Delete permanently");
        press("Delete permanently");
        settle(600);
        assert!(manager(is_open).unwrap() && done.borrow().is_empty());
        press("Delete permanently");
        assert!(until(2000, is_shut));
        assert_eq!(done.take(), [Change::Delete(vec![file.clone()])]);
        // A new name is written first, and only then is anything asked for.
        right_click(hwnd, manager(|m| row(m, 1)).unwrap());
        assert!(until(2000, is_open));
        press("Rename");
        assert!(until(2000, |m| is_shut(m) && m.windows[0].files.is_naming()));
        assert!(done.borrow().is_empty());
        post(hwnd, WM_CHAR, 'n' as usize, (0, 0));
        key(hwnd, VK_RETURN);
        assert!(until(2000, |_| !done.borrow().is_empty()));
        let [Change::Rename(_, names)] = &done.take()[..] else {
            panic!()
        };
        assert_eq!(names[..], [(file.clone(), "n.txt".to_string())]);
        // Nothing was done to a file by anybody here.
        assert!(file.exists());
        // The window goes, and the menu with it.
        right_click(hwnd, manager(|m| row(m, 1)).unwrap());
        assert!(until(2000, is_open));
        post(hwnd, WM_CLOSE, 0, (0, 0));
        assert!(until(2000, |m| m.windows.is_empty()));
        assert!(manager(|m| m.menus.sheet.is_none() && !m.menus.is_open()).unwrap());
        leave()
    })
}
#[test]
fn the_keyboard_goes_through_it() {
    on_stage(|| {
        let dir = few("menu-keys");
        let hwnd = open(&dir.0, Preferences::default());
        assert!(until(5000, is_there));
        record();
        key(hwnd, VK_HOME);
        key(hwnd, VK_APPS);
        assert!(until(2000, is_open));
        let at = || manager(|m| m.menus.open.as_ref().unwrap().menu.at).unwrap();
        assert_eq!(at(), Some(0));
        assert_eq!(names()[0], "Open");
        // The letters go to the menu, and find a row in it.
        for c in "new w".chars() {
            post(sheet(), WM_CHAR, c as usize, (0, 0))
        }
        let one = |m: &mut Manager| m.menus.open.as_ref().unwrap().menu.rows.len() == 1;
        assert!(until(2000, one));
        assert_eq!(names(), ["Open in new window"]);
        key(sheet(), VK_ESCAPE);
        assert!(until(2000, |m| !one(m)));
        key(sheet(), VK_ESCAPE);
        assert!(until(2000, is_shut));
        key(hwnd, VK_APPS);
        assert!(until(2000, is_open));
        key(sheet(), VK_DOWN);
        key(sheet(), VK_RETURN);
        assert!(until(2000, |m| m.windows[0].files.tabs.len() == 2));
        assert!(manager(is_shut).unwrap());
        leave()
    })
}
/// Wherever it is asked for, all of it is on the display.
#[test]
fn it_is_whole_at_the_edges_of_the_display() {
    on_stage(|| {
        let dir = few("menu-edges");
        let hwnd = open(&dir.0, Preferences::default());
        assert!(until(5000, is_there));
        record();
        let mut window = RECT::default();
        let area = work_area(frame::on_screen(hwnd, (0, 0)));
        for (x, y) in [(0, 0), (1, 0), (0, 1), (1, 1), (0, 2), (2, 1)] {
            unsafe {
                GetWindowRect(hwnd, &mut window).unwrap();
                let (w, h) = (window.right - window.left, window.bottom - window.top);
                let to = |k: i32, from: i32, end: i32, size: i32| match k {
                    0 => from,
                    1 => end - size,
                    _ => from + (end - from - size) / 2,
                };
                SetWindowPos(
                    hwnd,
                    None,
                    to(x, area.left, area.right, w),
                    to(y, area.top, area.bottom, h),
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                )
                .unwrap()
            }
            settle(30);
            let (w, h) = frame::size(hwnd);
            let k = frame::scale(hwnd);
            // The last corner of the list, and its middle.
            for at in [
                (w as i32 - 20, h as i32 - (30. * k) as i32),
                (w as i32 / 2, h as i32 / 2),
            ] {
                right_click(hwnd, at);
                assert!(until(2000, is_open));
                let card = manager(|m| {
                    let o = m.menus.open.as_ref().unwrap();
                    let (x, y) = o.corner;
                    let size = |u: f32| (u * o.scale).round() as i32;
                    RECT {
                        left: x,
                        top: y,
                        right: x + size(model::WIDTH),
                        bottom: y + size(o.menu.height()),
                    }
                })
                .unwrap();
                assert!(
                    card.left >= area.left && card.right <= area.right,
                    "{card:?}"
                );
                assert!(
                    card.top >= area.top && card.bottom <= area.bottom,
                    "{card:?}"
                );
                key(sheet(), VK_ESCAPE);
                assert!(until(2000, is_shut))
            }
        }
        leave()
    })
}
#[test]
fn a_place_and_a_tab_have_one_too() {
    on_stage(|| {
        let dir = few("menu-tabs");
        let hwnd = open(&dir.0, Preferences::default());
        assert!(until(5000, is_there));
        let done = record();
        let middle = |spot: Spot| {
            manager(|m| {
                let f = &m.windows[0].files;
                let at = f.control(spot).unwrap().at;
                let k = f.scale;
                (((at.x + 12.) * k) as i32, (at.mid() * k) as i32)
            })
            .unwrap()
        };
        assert!(until(3000, |m| m.windows[0]
            .files
            .control(Spot::Pin(0))
            .is_some()));
        right_click(hwnd, middle(Spot::Pin(0)));
        assert!(until(2000, is_open));
        assert_eq!(names()[1], "Open in new tab");
        key(sheet(), VK_ESCAPE);
        assert!(until(2000, is_shut));
        right_click(hwnd, middle(Spot::Tab(0)));
        assert!(until(2000, is_open));
        press("New tab");
        assert!(until(2000, |m| m.windows[0].files.tabs.len() == 2));
        right_click(hwnd, middle(Spot::Tab(0)));
        assert!(until(2000, is_open));
        press("Close other tabs");
        assert!(until(2000, |m| m.windows[0].files.tabs.len() == 1));
        assert!(done.borrow().is_empty());
        // What nobody can do yet does nothing, and stands nowhere.
        manager(|m| m.menus.hands = Box::new(OnlyCopies));
        key(hwnd, VK_HOME);
        for k in [VK_F2, VK_DELETE] {
            key(hwnd, k)
        }
        settle(100);
        key(hwnd, VK_APPS);
        assert!(until(2000, is_open));
        let stands = manager(|m| {
            let rows = &m.menus.open.as_ref().unwrap().menu.rows;
            rows.iter().any(|r| r.what == Do::Act(Act::Recycle))
        });
        assert_eq!(stands, Some(false));
        leave()
    })
}
/// The graphics card takes over in the middle of a movement. Under a menu it
/// waits, and the next menu is drawn by the card.
#[test]
fn no_other_device_takes_over_under_a_menu() {
    on_stage(|| {
        let dir = few("menu-device");
        let hwnd = open(&dir.0, Preferences::default());
        assert!(until(5000, is_there));
        assert!(until(3000, |m| m.menus.is_ready()));
        let at = manager(|m| row(m, 1)).unwrap();
        right_click(hwnd, at);
        assert!(until(2000, is_open));
        let Ok(card) = Card::new(false) else {
            println!("this PC has no graphics card");
            return leave();
        };
        // As if something had moved for long just before.
        manager(|m| {
            m.draw(0).unwrap();
            m.came(Ok(card))
        });
        settle(300);
        assert!(manager(|m| m.engine.warp && m.menus.is_open()).unwrap());
        // It sleeps until something happens, and does not ask again and again.
        let sleeps = |m: &mut Manager| {
            let still = m.menus.due().is_none() && !m.windows[0].dirty;
            still && m.plan().1.is_none_or(|t| t > now())
        };
        assert!(until(2000, sleeps));
        key(sheet(), VK_ESCAPE);
        assert!(until(2000, is_shut));
        assert!(until(2000, |m| !m.engine.warp));
        // At once, and then with its window made ready by the card.
        for ready in [false, true] {
            assert!(!ready || until(3000, |m| m.menus.is_ready()));
            right_click(hwnd, at);
            assert!(until(2000, is_open));
            settle(50);
            let picture = |m: &mut Manager| {
                let sheet = m.menus.sheet.as_ref().unwrap();
                assert!(!sheet.old && !m.engine.warp);
                sheet.screen.picture(&m.engine).unwrap().pixels
            };
            let pixels = manager(picture).unwrap();
            assert!(pixels.chunks(4).any(|p| p[3] > 200), "it is empty");
            key(sheet(), VK_ESCAPE);
            assert!(until(2000, is_shut))
        }
        leave()
    })
}
/// The bin and the page of Home in the real window: a right click there opens
/// our menu, and Windows' own is asked for nothing.
#[test]
fn the_places_have_a_menu_without_other_programs() {
    on_stage(|| {
        let hwnd = begin(Ask::Place(ask::Place::Bin), Preferences::default());
        assert!(until(9000, is_there));
        let done = record();
        let corner = |m: &mut Manager| {
            let f = &m.windows[0].files;
            let l = f.layout.panes[0].list;
            let at = (l.right() - 40., l.foot() - 8.);
            ((at.0 * f.scale) as i32, (at.1 * f.scale) as i32)
        };
        // Below the last file, or beside it where the bin is full.
        let at = manager(|m| {
            m.windows[0].files.act(::files::Deed::SelectNone);
            corner(m)
        });
        right_click(hwnd, at.unwrap());
        assert!(until(2000, is_open));
        let is_space = names()[0] == "Sort by";
        if is_space {
            assert_eq!(names(), ["Sort by", "Refresh", "Empty Recycle Bin"]);
            press("Empty Recycle Bin");
            assert!(until(2000, is_shut));
            assert_eq!(done.take(), [Change::EmptyBin])
        } else {
            assert_eq!(names(), ["Restore", "Copy as path"]);
            key(sheet(), VK_ESCAPE);
            assert!(until(2000, is_shut))
        }
        leave();
        let hwnd = begin(Ask::Home, Preferences::default());
        let pinned = |m: &mut Manager| {
            let f = &m.windows[0].files;
            m.windows[0].waits.is_none() && f.control(Spot::Cell(0, 0)).is_some()
        };
        assert!(until(5000, pinned));
        let done = record();
        let at = manager(|m| {
            let f = &m.windows[0].files;
            let at = f.control(Spot::Cell(0, 0)).unwrap().at;
            let k = f.scale;
            (((at.x + 12.) * k) as i32, (at.mid() * k) as i32)
        });
        right_click(hwnd, at.unwrap());
        assert!(until(2000, is_open));
        assert_eq!(names()[..2], ["Open", "Open in new tab"]);
        press("Open in new tab");
        assert!(until(2000, |m| m.windows[0].files.tabs.len() == 2));
        assert!(done.borrow().is_empty());
        leave()
    })
}
/// UI Automation itself, as Narrator uses it. Run it by hand:
/// `cargo test -p sable a_screen_reader -- --ignored`
#[test]
#[ignore = "needs a desktop session"]
fn a_screen_reader_reads_the_menu_and_presses_it() {
    use windows::{core::BSTR, Win32::System::Variant::VARIANT, Win32::UI::Accessibility::*};
    let dir = few("menu-reader");
    on_stage(|| {
        let hwnd = open(&dir.0, Preferences::default());
        assert!(until(5000, is_there));
        let done = record();
        key(hwnd, VK_HOME);
        key(hwnd, VK_DOWN);
        key(hwnd, VK_APPS);
        assert!(until(2000, is_open));
        let menu = sheet().0 as isize;
        beside(|| unsafe {
            let uia: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
            let menu = uia.ElementFromHandle(HWND(menu as _)).unwrap();
            assert_eq!(menu.CurrentControlType().unwrap(), UIA_MenuControlTypeId);
            let items = VARIANT::from(UIA_MenuItemControlTypeId.0);
            let items = uia
                .CreatePropertyCondition(UIA_ControlTypePropertyId, &items)
                .unwrap();
            let rows = menu.FindAll(TreeScope_Children, &items).unwrap();
            assert_eq!(rows.Length().unwrap(), 7);
            let row = |i| rows.GetElement(i).unwrap();
            assert_eq!(row(0).CurrentName().unwrap(), BSTR::from("Open"));
            assert_eq!(row(2).CurrentName().unwrap(), BSTR::from("Copy"));
            assert_eq!(
                row(2).CurrentAcceleratorKey().unwrap(),
                BSTR::from("Ctrl+C")
            );
            let place = |e: &IUIAutomationElement, what| {
                i32::try_from(&e.GetCurrentPropertyValue(what).unwrap()).unwrap()
            };
            assert_eq!(place(&row(2), UIA_PositionInSetPropertyId), 3);
            assert_eq!(place(&row(2), UIA_SizeOfSetPropertyId), 7);
            let last: IUIAutomationInvokePattern =
                row(5).GetCurrentPatternAs(UIA_InvokePatternId).unwrap();
            last.Invoke().unwrap()
        });
        assert!(until(2000, is_shut));
        assert_eq!(done.take(), [Change::Recycle(vec![dir.0.join("a.txt")])]);
        leave()
    })
}
/// How long it takes from the button let go to a picture that is handed to
/// the display, and what a hundred thousand chosen files add. Run it by name,
/// with `--release --nocapture`.
#[test]
#[ignore = "Measures. Run by name"]
fn lab_of_the_menu() {
    use std::time::Instant;
    on_stage(|| {
        let dir = few("menu-lab");
        for i in 0..200 {
            dir.file(&format!("file {i}.txt"));
        }
        for warp in [true, false] {
            let hwnd = open(&dir.0, Preferences::default());
            assert!(until(5000, is_there));
            record();
            if !warp {
                manager(|m| m.hand_over(Card::new(false).unwrap()).unwrap());
            }
            // Without its window made ahead, and then with it.
            let at = manager(|m| {
                m.drop_menu();
                row(m, 1)
            })
            .unwrap();
            let once = || {
                right_click(hwnd, at);
                assert!(until(2000, is_open));
                let took = manager(|m| m.menus.took * 1000.).unwrap();
                settle(20);
                key(sheet(), VK_ESCAPE);
                assert!(until(2000, is_shut));
                took
            };
            let cold = once();
            settle(700);
            let first = once();
            let mut all: Vec<f64> = (0..30).map(|_| once()).collect();
            all.sort_by(f64::total_cmp);
            let by = manager(|m| m.engine.warp);
            println!(
                "processor draws: {by:?}. Nothing ready {cold:.1} ms, the first {first:.1}, then {:.1} (middle), {:.1} (most)",
                all[15], all[29]
            );
            leave()
        }
        // A hundred thousand files chosen.
        let names: Vec<String> = (0..100_000).map(|i| format!("file {i}.txt")).collect();
        let list = listing::Listing::sample(names.iter().map(|n| (n.as_str(), 1, 1, 0)));
        let list = Arc::new(list);
        let from = Instant::now();
        let p = model::Picked::new(dir.0.clone(), list, (0..100_000).collect());
        println!(
            "100,000 chosen, all of one type {:?}: {:.2} ms",
            p.ending(),
            from.elapsed().as_secs_f64() * 1000.
        )
    })
}
/// The real window with its menu, as the compositor has them.
#[test]
#[ignore = "Writes pictures to the folder in SABLE_REVIEW"]
fn look_at_the_real_menu() {
    let Ok(dir) = std::env::var("SABLE_REVIEW") else {
        return;
    };
    on_stage(|| {
        let files = few("menu-real");
        for (name, style, material) in [
            ("sable", InterfaceStyle::Sable, Material::LiquidGlass),
            ("light", InterfaceStyle::Sable, Material::LightLiquidGlass),
            ("dither", InterfaceStyle::Dither, Material::PureObsidian),
            ("focus", InterfaceStyle::Focus, Material::PureObsidian),
        ] {
            let prefs = Preferences {
                interface_style: style,
                material,
                ..Default::default()
            };
            let hwnd = open(&files.0, prefs);
            assert!(until(5000, is_there));
            record();
            right_click(hwnd, manager(|m| row(m, 1)).unwrap());
            assert!(until(2000, is_open));
            settle(200);
            let image = photograph(sheet());
            let path = Path::new(&dir).join(format!("real-menu-{name}.png"));
            std::fs::write(path, encode_png(&image).unwrap()).unwrap();
            leave()
        }
    })
}
