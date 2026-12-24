//! What the user has chosen for Files: by a key here, or in Settings, which
//! is another process.
use super::*;
use ::files::Row;
use windows::{
    core::HSTRING,
    Win32::Storage::FileSystem::{SetFileAttributesW, FILE_ATTRIBUTE_HIDDEN},
};

/// The Settings of a running Sable change something.
fn settings(data: &Path, how: impl FnOnce(&mut Choices)) {
    let old = choices::read(data).0;
    let mut new = old;
    how(&mut new);
    choices::write(data, choices::changed(&old, &new)).unwrap();
}
fn rows(m: &Manager) -> Vec<usize> {
    let count = |w: &Win| w.files.pane().folder.as_ref().map_or(0, |f| f.rows.len());
    m.windows.iter().map(count).collect()
}
fn ask(ask: Ask) -> HWND {
    let post = manager(|m| m.post.clone()).unwrap();
    let errand = Errand::within(Duration::from_secs(5));
    HWND(beside(|| post.show(ask, errand)).expect("a window") as _)
}

#[test]
fn a_choice_is_kept_and_holds_in_every_window() {
    on_stage(|| {
        let (dir, data) = (Scratch::new("chosen"), Scratch::new("chosen-data"));
        for i in 0..4 {
            dir.file(&format!("{i}.txt"));
        }
        let hidden = HSTRING::from(dir.file("hidden.txt").as_path());
        unsafe { SetFileAttributesW(&hidden, FILE_ATTRIBUTE_HIDDEN) }.unwrap();
        settings(&data.0, |c| c.row = Row::High);
        let folder = || Ask::Folder(dir.0.clone());
        let first = begin_in(Some(&data.0), folder(), Preferences::default());
        assert!(until(5000, is_there));
        manager(|m| said(m.open(folder())));
        assert!(until(5000, |m| rows(m) == [4, 4]));
        let high = |m: &Manager| m.windows.iter().all(|w| w.files.row == Row::High);
        assert_eq!(manager(|m| high(m)), Some(true));
        // By the key, in one of them.
        manager(|m| {
            m.windows[0].files.decide(|c| c.hidden = true);
            m.serve(first)
        });
        assert!(until(5000, |m| rows(m) == [5, 5]));
        let written = || choices::read(&data.0).0;
        assert!(until(5000, |_| written().hidden));
        assert_eq!(written().row, Row::High, "nothing else is touched");
        // In Settings, while the windows are open.
        assert!(until(5000, |m| m.settings.is_some()));
        settings(&data.0, |c| (c.hidden, c.row) = (false, Row::Low));
        assert!(until(5000, |m| rows(m) == [4, 4]));
        let low = |m: &mut Manager| m.windows.iter().all(|w| w.files.row == Row::Low);
        assert!(until(5000, low));
        // The last one is not lost when the process ends at once.
        manager(|m| {
            m.windows[0].files.decide(|c| c.endings = false);
            m.serve(first);
            m.work.finish()
        });
        assert!(!written().endings && !written().hidden);
        leave()
    })
}

/// Keys that are pressed one after another while the file is being written.
/// What is read of it in between is older than the last of them.
#[test]
fn a_quick_hand_is_not_undone_by_what_was_just_written() {
    on_stage(|| {
        let (dir, data) = (mixed("quick", 4), Scratch::new("quick-data"));
        let ask = Ask::Folder(dir.0.clone());
        let first = begin_in(Some(&data.0), ask, Preferences::default());
        assert!(until(5000, is_there));
        assert!(until(5000, |m| m.settings.is_some()));
        for i in 0..40 {
            let on = i % 2 == 0;
            manager(|m| {
                m.windows[0].files.decide(|c| c.hidden = on);
                m.serve(first)
            });
            let stays = !until(if i % 5 == 0 { 40 } else { 3 }, |m| m.chosen.hidden != on);
            assert!(stays, "{i}")
        }
        settle(300);
        assert!(!manager(|m| m.chosen.hidden).unwrap());
        assert!(!choices::read(&data.0).0.hidden);
        leave()
    })
}

/// Tabs instead of windows, and the page that is opened without a folder.
#[test]
fn a_folder_comes_in_a_tab_where_the_user_wants_that() {
    on_stage(|| {
        let (dir, data) = (mixed("tabs", 30), Scratch::new("tabs-data"));
        settings(&data.0, |c| (c.tabs, c.start) = (true, Place::Pc));
        let inside = |name: &str| dir.0.join(name);
        let folder = Ask::Folder(dir.0.clone());
        let first = begin_in(Some(&data.0), folder, Preferences::default());
        assert!(until(5000, is_there));
        let tabs = || manager(|m| m.windows.iter().map(|w| w.files.tabs.len()).collect());
        let tabs = || -> Vec<usize> { tabs().unwrap() };
        assert_eq!(ask(Ask::Folder(inside("Folder 0"))), first);
        assert_eq!(tabs(), [2]);
        // One that is open is not opened again.
        let select = Ask::Select {
            folder: dir.0.clone(),
            names: vec!["A file with a name 7.png".into()],
        };
        assert_eq!(ask(select), first);
        assert_eq!(tabs(), [2]);
        // A file in a folder that is not open yet is chosen there.
        std::fs::write(inside("Folder 9").join("x.txt"), "x").unwrap();
        let select = Ask::Select {
            folder: inside("Folder 9"),
            names: vec!["x.txt".into()],
        };
        assert_eq!(ask(select), first);
        assert_eq!(tabs(), [3]);
        let chosen = |m: &mut Manager| {
            let f = m.windows[0].files.pane().folder.as_ref();
            f.is_some_and(|f| f.chosen.count() == 1)
        };
        assert!(until(5000, chosen));
        // Win+E leads to where the user starts.
        assert_eq!(ask(Ask::Home), first);
        let at = |m: &mut Manager| m.windows[0].files.pane().path.clone();
        assert_eq!(manager(at), Some(Place::Pc.path()));
        assert_eq!(tabs(), [4]);
        // The one that was used last takes the next.
        let second = manager(|m| said(m.open(Ask::Folder(inside("Folder 18"))))).flatten();
        assert!(until(5000, |m| m.windows[1].waits.is_none()));
        assert_eq!(ask(Ask::Folder(inside("Folder 27"))), second.unwrap());
        assert_eq!(tabs(), [4, 2]);
        // Whoever has waited too long opens the folder elsewhere, and there
        // is no tab for it here.
        let post = manager(|m| m.post.clone()).unwrap();
        let late = Asked::new(Errand::within(Duration::from_millis(1)));
        std::thread::sleep(Duration::from_millis(5));
        post.send(News::Ask(Ask::Folder(std::env::temp_dir()), late));
        settle(100);
        assert_eq!(tabs(), [4, 2]);
        leave()
    })
}

/// A folder of Windows' own looks as Windows has it from the first picture
/// on, and nothing is asked for later.
#[test]
fn folders_may_look_as_windows_has_them() {
    on_stage(|| {
        let (dir, data) = (mixed("own", 30), Scratch::new("own-data"));
        settings(&data.0, |c| c.windows_icons = true);
        let folder = Ask::Folder(dir.0.clone());
        let hwnd = begin_in(Some(&data.0), folder, Preferences::default());
        assert!(until(5000, is_there));
        // Those of the side come after it.
        let whole = |m: &mut Manager| {
            let (own, kinds) = m.windows[0].files.missing();
            own.is_empty() && kinds.is_empty()
        };
        assert!(until(5000, whole));
        settle(200);
        let windows = photograph(hwnd);
        keep("folders-windows.png", &windows);
        settings(&data.0, |c| c.windows_icons = false);
        assert!(until(5000, |m| !m.chosen.windows_icons));
        settle(200);
        let ours = photograph(hwnd);
        keep("folders-sable.png", &ours);
        assert!(apart(&windows, &ours).1 > 500);
        leave()
    })
}
