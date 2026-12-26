//! Review of the search below, 26 December 2026. A test that is red is a
//! finding.
use super::*;

/// Somebody goes to another folder, and looks below the old one before the
/// new one is there. Then the window is closed. Nobody waits for the search
/// any more, so it has to end, as with Escape. It counts what it still tells.
#[test]
fn a_search_from_a_folder_that_is_being_left_ends_with_it() {
    let (dir, other) = (crowd("belowleft", 40), tree("belowleftelse", &["a.txt"]));
    on_stage(|| {
        let hwnd = open(&dir.0, Preferences::default());
        assert!(until(20_000, is_there));
        act(|f| {
            f.show(&other.0, vec![]);
            f.key(Key::Letter('F'), CTRL, false);
            f.write("same");
            f.key(Key::Letter('F'), CTRL, false)
        });
        assert!(until(8000, |m| {
            let p = m.windows[0].files.pane();
            p.path == other.0 && p.folder.is_some()
        }));
        let waits = manager(|m| m.windows[0].files.tickets().len());
        assert_eq!(waits, Some(0), "nobody waits for it");
        unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).unwrap() }
        assert!(until(3000, |m| m.windows.is_empty()));
        // One part may have been on its way.
        let told = |m: &mut Manager| m.work.hunts.load(Relaxed);
        let (before, goes_on) = (manager(told).unwrap(), manager(hunts).unwrap());
        assert!(until(60_000, |m| hunts(m) == 0));
        let after = manager(told).unwrap();
        println!("{goes_on} went on, and told {} parts more", after - before);
        assert!(after <= before + 1, "{} parts for nobody", after - before);
        leave()
    })
}
