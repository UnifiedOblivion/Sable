//! Only the folders of the last closed window. A separate file lets Settings
//! discard them even when Files is not running, without touching folder views.
use super::{choices, Files, Manager, Place, Tab};
use platform_win::{apart, listing, storage};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read},
    os::windows::fs::MetadataExt,
    path::{Component, Path, PathBuf},
    sync::Arc,
};

const FILE: &str = "files-session.json";
const TABS: usize = 32;
const PATH_BYTES: usize = 2048;
// Two paths per tab, including room for escaped backslashes and field names.
const BYTES: usize = TABS * (4 * PATH_BYTES + 256);

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Session {
    tab: usize,
    tabs: Vec<Folders>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Folders {
    left: PathBuf,
    right: Option<PathBuf>,
    pane: usize,
    share: f32,
}

/// A place, or a plain absolute drive path. This runs on the window thread,
/// so use the letters already reported by the settings worker. Even asking
/// for the current list again can touch the disk.
fn allowed(path: &Path, apart: &[char]) -> bool {
    let Some(text) = path.to_str().filter(|s| s.len() <= PATH_BYTES) else {
        return false;
    };
    if Place::of(path).is_some() {
        return true;
    }
    let [drive, b':', b'\\', ..] = text.as_bytes() else {
        return false;
    };
    if !drive.is_ascii_alphabetic() || apart::letter_of(path).is_none_or(|c| apart.contains(&c)) {
        return false;
    }
    let tail = &text[3..];
    tail.is_empty()
        || tail
            .strip_suffix('\\')
            .unwrap_or(tail)
            .split('\\')
            .all(|name| !name.ends_with([' ', '.']) && ::files::names::wrong(name).is_none())
}

impl Session {
    fn of(files: &Files, apart: &[char]) -> Self {
        // Include the chosen tab even after opening a large selection.
        let start = files.tab.saturating_sub(TABS - 1);
        let mut session = Self::default();
        let shared = files.shared.borrow();
        for (i, t) in files.tabs.iter().enumerate().skip(start).take(TABS) {
            let path = |p| {
                t.folder(p)
                    .filter(|f| !shared.is_far(f) && allowed(f, apart))
            };
            session.add(i < files.tab, path(0), path(1), t.pane, t.share)
        }
        session
    }
    /// Keep the other pane when just one folder must be dropped. Count only
    /// surviving tabs before the selected one.
    fn add(
        &mut self,
        before: bool,
        left: Option<&Path>,
        right: Option<&Path>,
        pane: usize,
        share: f32,
    ) {
        let Some(first) = left.or(right) else { return };
        self.tab += usize::from(before);
        self.tabs.push(Folders {
            left: first.into(),
            right: left.and(right).map(PathBuf::from),
            pane,
            share,
        })
    }
    fn checked(&self, apart: &[char]) -> Self {
        let mut checked = Self::default();
        for (i, t) in self.tabs.iter().take(TABS).enumerate() {
            let left = Some(t.left.as_path()).filter(|p| allowed(p, apart));
            let right = t.right.as_deref().filter(|p| allowed(p, apart));
            checked.add(i < self.tab, left, right, t.pane, t.share)
        }
        checked.tab = checked.tab.min(checked.tabs.len().saturating_sub(1));
        checked
    }
    /// Called on the startup worker. A damaged session has no bearing on any
    /// other setting, and no copy or damaged file is kept.
    pub(super) fn read(data: &Path, restore: bool, found: choices::Found) -> Option<Self> {
        let path = data.join(FILE);
        if !restore {
            if found != choices::Found::Held && path.exists() {
                let _alone = choices::Alone::on(data).ok()?;
                let (current, found) = choices::read(data);
                if !current.restore && found != choices::Found::Held {
                    let _ = forget_session(data);
                }
            }
            return None;
        }
        let mut bytes = vec![];
        fs::File::open(path)
            .ok()?
            .take(BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        if bytes.len() > BYTES {
            return None;
        }
        let saved: Self = serde_json::from_slice(&bytes).ok()?;
        Some(saved.checked(&apart::now()))
    }
    pub(super) fn write(&self, data: &Path) -> io::Result<()> {
        // A close may have been queued just before Settings switched this
        // off. Check again under the same lock as the switch and its cleanup.
        let _alone = choices::Alone::on(data)?;
        let (current, found) = choices::read(data);
        if found == choices::Found::Held {
            return Err(io::ErrorKind::WouldBlock.into());
        }
        let saved = self.checked(&apart::now());
        if !current.restore || saved.tabs.is_empty() {
            return forget_session(data);
        }
        storage::save(&data.join(FILE), &serde_json::to_vec(&saved)?)
    }
    pub(super) fn restore(&self, files: &mut Files, apart: &[char]) -> bool {
        let saved = self.checked(apart);
        if saved.tabs.is_empty() {
            return false;
        }
        files.tabs = saved
            .tabs
            .into_iter()
            .map(|t| Tab::unread(t.left, t.right, t.pane, t.share))
            .collect();
        files.tab = saved.tab;
        files.wake();
        files.lay();
        true
    }
}

impl Manager {
    pub(super) fn remember_window(&mut self, i: usize) {
        let window = &self.windows[i];
        if !self.chosen.restore || window.waits.is_some() {
            return;
        }
        let session = Arc::new(Session::of(&window.files, &self.apart));
        self.work.remember(&session);
        self.session = Some(session)
    }
}

/// Called while holding choices::Alone.
pub(crate) fn forget_session(data: &Path) -> io::Result<()> {
    match fs::remove_file(data.join(FILE)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}

/// Only on a reader thread, before loading a folder that nobody explicitly
/// asked for. A mapped drive or a link may point to a server. Check each
/// directory before crossing it, including cloud placeholders.
pub(super) fn available(path: &Path) -> Result<(), listing::Trouble> {
    use listing::Trouble;
    use windows::Win32::Storage::FileSystem::*;
    if Place::of(path).is_some() {
        return Ok(());
    }
    if apart::holds(path) {
        return Err(Trouble::KeptOut);
    }
    if listing::is_far(path) {
        return Err(Trouble::Away);
    }
    let skip = FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
    let mut at = PathBuf::new();
    for component in path.components() {
        at.push(component);
        if matches!(component, Component::Prefix(_)) {
            continue;
        }
        let meta = fs::symlink_metadata(&at).map_err(|e| match (e.kind(), at.parent()) {
            (io::ErrorKind::NotFound, Some(parent)) => Trouble::Gone(parent.to_owned()),
            (io::ErrorKind::PermissionDenied, _) => Trouble::Refused,
            _ => Trouble::Away,
        })?;
        // A locally available cloud folder may carry a reparse tag.
        // Name surrogates (junctions and symlinks) must never be followed.
        if meta.file_type().is_symlink() || meta.file_attributes() & skip.0 != 0 {
            return Err(Trouble::Away);
        }
        if !meta.is_dir() {
            return Err(Trouble::NotFolder);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files_window::{ask, manager, stage::*, Ask};
    use render::Preferences;

    fn choose(data: &Path, restore: bool) {
        let mut what = choices::Names::new();
        what.insert("restore".into(), restore.into());
        assert_eq!(choices::write(data, what).unwrap().restore, restore);
    }

    #[test]
    fn a_fresh_home_restores_the_last_window_without_its_files_or_edits() {
        on_stage(|| {
            let data = Scratch::new("session");
            let folder = Scratch::new("session-folder");
            folder.file("selected.txt");
            let select = Ask::Select {
                folder: folder.0.clone(),
                names: vec!["selected.txt".into()],
            };
            choose(&data.0, true);
            begin_in(Some(&data.0), select.clone(), Preferences::default());
            assert!(until(5000, is_there));
            manager(|m| {
                let f = &mut m.windows[0].files;
                assert_eq!(f.pane().folder.as_ref().unwrap().chosen.count(), 1);
                f.pane_mut().filter.text = "private search".into();
                f.open_tab(&Place::Home.path(), false);
                f.act(::files::Deed::Split);
                f.show(&Place::Pc.path(), vec![]);
                f.tabs[1].share = 0.625;
                f.write_path(Some("unfinished address"));
                m.close(0);
                // Reopening before the delayed write sees the same session.
                m.ask(Ask::Home).unwrap();
                let f = &m.windows[0].files;
                assert_eq!((f.tabs.len(), f.tab, f.at_pane()), (2, 1, 1));
                assert_eq!(f.tabs[1].share, 0.625);
                assert_eq!(f.panes()[0].path, Place::Home.path());
                assert_eq!(f.pane().path, Place::Pc.path());
                assert!(f.address.is_none() && f.tickets().is_empty());
                assert_eq!(f.tabs[0].folder(0), Some(folder.0.as_path()));
                assert!(f.tabs[0].panes[0].filter.text.is_empty());
                // A second Win+E must not duplicate the restored tabs.
                let second = m.open(Ask::Home).unwrap();
                let i = m.at(second).unwrap();
                assert_eq!(m.windows[i].files.tabs.len(), 1);
                m.let_go(i);
                m.work.finish();
            })
            .unwrap();
            leave();
            let written = fs::read_to_string(data.0.join(FILE)).unwrap();
            for private in ["selected.txt", "private search", "unfinished address"] {
                assert!(!written.contains(private));
            }
            begin_in(Some(&data.0), Ask::Home, Preferences::default());
            manager(|m| {
                assert_eq!(m.windows[0].files.tab, 1);
                for ask in [
                    Ask::Folder(folder.0.clone()),
                    select,
                    Ask::Place(ask::Place::ThisPc),
                ] {
                    let target = super::super::leads_to(&ask, Place::Home).0;
                    let hwnd = m.open(ask).unwrap();
                    let i = m.at(hwnd).unwrap();
                    let f = &m.windows[i].files;
                    assert_eq!(f.tabs.len(), 1);
                    assert_eq!(f.pane().bound_for(), target);
                    m.let_go(i);
                }
                // Switching off must also empty the window process's cache.
                let mut choices = m.chosen;
                choices.restore = false;
                m.shared.borrow_mut().choose(choices);
                m.take_choices();
                assert!(m.session.is_none());
                let hwnd = m.open(Ask::Home).unwrap();
                let f = &m.windows[m.at(hwnd).unwrap()].files;
                assert_eq!(f.tabs.len(), 1);
                assert_eq!(f.pane().path, choices.start.path());
            })
            .unwrap();
            leave();
        })
    }

    #[test]
    fn a_bulk_exit_keeps_the_most_recent_window_and_flushes_before_shutdown_returns() {
        on_stage(|| {
            let data = Scratch::new("session-end");
            choose(&data.0, true);
            let home = begin_in(Some(&data.0), Ask::Home, Preferences::default());
            manager(|m| {
                let pc = m.ask(Ask::Place(ask::Place::ThisPc)).unwrap();
                for w in &mut m.windows {
                    w.waits = None;
                    w.used = if w.hwnd == pc { 2. } else { 1. };
                }
                let saved = || {
                    Session::read(&data.0, true, choices::Found::Whole)
                        .unwrap()
                        .tabs[0]
                        .left
                        .clone()
                };
                m.end_session(home);
                assert!(!data.0.join(FILE).exists());
                m.end_session(pc);
                assert_eq!(saved(), Place::Pc.path());
                let i = m.at(home).unwrap();
                m.windows[i].used = 3.;
                m.leave();
                assert!(m.windows.is_empty());
                m.work.flush_kept();
                assert_eq!(saved(), Place::Home.path());
            })
            .unwrap();
            leave();
        })
    }

    #[test]
    fn disabling_discards_the_session_even_if_a_close_is_pending() {
        let data = Scratch::new("session-off");
        let file = data.0.join(FILE);
        let mut session = Session::default();
        session.add(false, Some(&Place::Pc.path()), None, 0, 0.5);
        assert!(!choices::read(&data.0).0.restore);
        session.write(&data.0).unwrap();
        assert!(!file.exists());
        choose(&data.0, true);
        session.write(&data.0).unwrap();
        assert!(file.is_file());
        choose(&data.0, false);
        assert!(!file.exists());
        session.write(&data.0).unwrap();
        choose(&data.0, true);
        assert!(!file.exists());
    }

    #[test]
    fn unsafe_folders_are_dropped_without_losing_the_other_pane_or_the_active_tab() {
        for bad in [
            "",
            "relative",
            "shell:AppsFolder",
            r"C:here",
            r"\\server\share",
            r"\\?\C:\folder",
            r"\\.\NUL",
            r"C:\..",
            r"C:\one\.\two",
            r"C:\one:stream",
            r"C:\NUL.txt",
            r"C:\bad.",
            "C:\\a\0b",
            r"Q:\folder",
        ] {
            assert!(!allowed(Path::new(bad), &['Q']), "{bad:?}")
        }
        assert!(!allowed(
            Path::new(&format!("C:\\{}", "a".repeat(PATH_BYTES))),
            &[]
        ));
        let mut saved = Session::default();
        let blocked = Path::new(r"Q:\folder");
        saved.add(true, Some(blocked), None, 0, 0.5);
        saved.add(true, Some(&Place::Home.path()), None, 0, 0.5);
        saved.add(false, Some(blocked), Some(Path::new(r"C:\音楽")), 1, 0.4);
        let checked = saved.checked(&['Q']);
        assert_eq!((checked.tabs.len(), checked.tab), (2, 1));
        assert_eq!(checked.tabs[1].left, Path::new(r"C:\音楽"));
        assert!(checked.tabs[1].right.is_none());
    }

    #[test]
    fn damaged_and_large_sessions_are_bounded_and_unavailable_paths_are_safe() {
        let data = Scratch::new("session-bounds");
        let path = data.0.join(FILE);
        let read = || Session::read(&data.0, true, choices::Found::Whole);
        fs::write(&path, b"{").unwrap();
        assert!(read().is_none());
        let mut many = Session::default();
        for _ in 0..TABS * 2 {
            many.add(true, Some(&Place::Pc.path()), None, 0, 0.5);
        }
        let mut bytes = serde_json::to_vec(&many).unwrap();
        fs::write(&path, &bytes).unwrap();
        let bounded = read().unwrap();
        assert_eq!((bounded.tabs.len(), bounded.tab), (TABS, TABS - 1));
        bytes.resize(BYTES + 1, b' ');
        fs::write(&path, bytes).unwrap();
        assert!(read().is_none());
        assert_eq!(available(&path), Err(listing::Trouble::NotFolder));
        assert_eq!(
            available(&data.0.join("missing")),
            Err(listing::Trouble::Gone(data.0.clone()))
        );
    }
}
