//! Files under headings in a real window: put together by a worker, with
//! Windows' own words for the types, and read by a screen reader.
use super::*;
use ::files::Deed;
use platform_win::listing::By;

/// What is said of each group that has files.
fn heads(m: &Manager) -> Vec<String> {
    let f = m.windows[0].files.pane().folder.as_ref();
    f.map_or(vec![], |f| (0..99).filter_map(|of| f.said_of(of)).collect())
}
fn group(hwnd: HWND, by: By) {
    let hwnd = hwnd.0 as isize;
    manager(move |m| {
        m.windows[0].files.act(Deed::Group(Some(by)));
        m.windows[0].dirty = true;
        m.serve(HWND(hwnd as _))
    });
    assert!(until(5000, |m| !heads(m).is_empty()));
}

#[test]
fn files_are_put_together_by_windows_own_words() {
    on_stage(|| {
        let dir = mixed("groups", 54);
        let hwnd = open(&dir.0, Preferences::default());
        assert!(until(5000, is_there));
        group(hwnd, By::Kind);
        let px = manager(|m| m.windows[0].files.icon_px()).unwrap();
        // Six folders, and nine files of each type.
        let types = ["txt", "png", "docx", "zip", "rs", "mp3"];
        let mut all: Vec<String> = types
            .iter()
            .map(|t| listing::known_kind(t, px).unwrap().words.to_string())
            .collect();
        all.sort_by(|a, b| listing::compare(a, b));
        let said = |n: usize| move |words: &String| words::group_of(words, n);
        let mut all: Vec<String> = all.iter().map(said(9)).collect();
        all.insert(0, said(6)(&"Folders".to_string()));
        assert_eq!(manager(|m| heads(m)).unwrap(), all);
        // One more of a type is in its group as soon as it is there.
        dir.file("Another.zip");
        let zip = listing::known_kind("zip", px).unwrap().words.to_string();
        let more = said(10)(&zip);
        assert!(until(5000, |m| heads(m).contains(&more)));
        // The folder below is grouped the same way, and so is this one when
        // somebody comes back: its first picture has the headings already.
        let below = dir.0.join("Folder 0");
        std::fs::write(below.join("one.rs"), "1").unwrap();
        let show = |path: PathBuf| {
            let hwnd = hwnd.0 as isize;
            manager(move |m| {
                m.windows[0].files.show(&path, vec![]);
                m.serve(HWND(hwnd as _))
            });
        };
        show(below.clone());
        assert!(until(5000, |m| m.windows[0].files.pane().path == below));
        assert_eq!(manager(|m| heads(m).len()), Some(1));
        show(dir.0.clone());
        assert!(until(5000, |m| m.windows[0].files.pane().path == dir.0));
        assert!(manager(|m| heads(m)).unwrap().contains(&more));
        leave()
    })
}

/// Headings as a screen reader has them: each says how many files it has and
/// whether it is open, can be folded and chosen, and the lines of the grid
/// are counted on through the groups.
#[test]
#[ignore = "needs a desktop session"]
fn a_screen_reader_reads_and_folds_groups() {
    use windows::{core::BSTR, Win32::System::Variant::VARIANT, Win32::UI::Accessibility::*};
    let dir = Scratch::new("heads");
    for i in 0..60 {
        let name = format!("file {i:02}.txt");
        // Ten that hold nothing, and fifty small ones.
        std::fs::write(dir.0.join(name), &b"abc"[..if i < 10 { 0 } else { 3 }]).unwrap()
    }
    on_stage(|| {
        let hwnd = open(&dir.0, Preferences::default()).0 as isize;
        assert!(until(5000, is_there));
        manager(|m| {
            let look = Deed::Look(::files::Shape::Icons(96));
            m.windows[0].files.act(look)
        });
        group(HWND(hwnd as _), By::Size);
        settle(100);
        let across = manager(|m| m.windows[0].files.grid(0).across as i32).unwrap();
        beside(|| unsafe {
            let uia: IUIAutomation =
                CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER).unwrap();
            let window = uia.ElementFromHandle(HWND(hwnd as _)).unwrap();
            let find = |of: &IUIAutomationElement, what, value: VARIANT| {
                let is = uia.CreatePropertyCondition(what, &value).unwrap();
                of.FindFirst(TreeScope_Descendants, &is)
            };
            let list = VARIANT::from(UIA_ListControlTypeId.0);
            let list = find(&window, UIA_ControlTypePropertyId, list).unwrap();
            let head = |name: &str| find(&list, UIA_NamePropertyId, VARIANT::from(name));
            let small = head("Under 100 KB, 50 items").unwrap();
            assert_eq!(small.CurrentControlType().unwrap(), UIA_GroupControlTypeId);
            let grid: IUIAutomationGridPattern =
                list.GetCurrentPatternAs(UIA_GridPatternId).unwrap();
            let lines = |n: i32| (n as u32).div_ceil(across as u32) as i32;
            assert_eq!(grid.CurrentRowCount().unwrap(), lines(50) + lines(10));
            // The first of the second group begins a line of its own.
            let first = grid.GetItem(lines(50), 0).unwrap();
            assert_eq!(first.CurrentName().unwrap(), BSTR::from("file 00.txt"));
            let place: IUIAutomationGridItemPattern =
                first.GetCurrentPatternAs(UIA_GridItemPatternId).unwrap();
            let at = (place.CurrentRow().unwrap(), place.CurrentColumn().unwrap());
            assert_eq!(at, (lines(50), 0));
            // What a line has no file for is not there.
            if 50 % across > 0 {
                assert!(grid.GetItem(lines(50) - 1, across - 1).is_err())
            }
            let wait = |what: &str, is: &dyn Fn() -> bool| {
                let from = std::time::Instant::now();
                while !is() {
                    assert!(from.elapsed() < Duration::from_secs(3), "{what}");
                    std::thread::sleep(Duration::from_millis(20))
                }
            };
            let chosen: IUIAutomationSelectionItemPattern = small
                .GetCurrentPatternAs(UIA_SelectionItemPatternId)
                .unwrap();
            chosen.Select().unwrap();
            wait("chosen", &|| {
                chosen.CurrentIsSelected().is_ok_and(|on| on.as_bool())
            });
            let fold: IUIAutomationExpandCollapsePattern = small
                .GetCurrentPatternAs(UIA_ExpandCollapsePatternId)
                .unwrap();
            let state = || fold.CurrentExpandCollapseState().unwrap();
            assert_eq!(state(), ExpandCollapseState_Expanded);
            fold.Collapse().unwrap();
            wait("folded", &|| state() == ExpandCollapseState_Collapsed);
            assert_eq!(grid.CurrentRowCount().unwrap(), lines(10));
            // The keyboard waits on the heading, and nothing is chosen.
            assert!(small.CurrentHasKeyboardFocus().unwrap().as_bool());
            assert!(!chosen.CurrentIsSelected().unwrap().as_bool());
            let empty = head("Empty, 10 items").unwrap();
            empty.SetFocus().unwrap();
            wait("focus", &|| {
                empty.CurrentHasKeyboardFocus().is_ok_and(|on| on.as_bool())
            });
            fold.Expand().unwrap();
            wait("open", &|| state() == ExpandCollapseState_Expanded)
        });
        leave()
    })
}
