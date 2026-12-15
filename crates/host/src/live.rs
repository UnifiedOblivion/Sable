use super::*;
use native::*;
use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
fn worker<T: Send + 'static>(
    msg: u32,
    mode: COINIT,
    f: impl FnOnce() -> T + Send + 'static,
) -> std::thread::JoinHandle<T> {
    let id = unsafe { GetCurrentThreadId() };
    std::thread::spawn(move || unsafe {
        let initialized = CoInitializeEx(None, mode).is_ok();
        let result = f();
        if initialized {
            CoUninitialize()
        }
        let _ = PostThreadMessageW(id, msg, WPARAM(0), LPARAM(0));
        result
    })
}
impl App {
    pub fn watch(&mut self, proof_dir: Option<&std::path::Path>) {
        let id = unsafe { GetCurrentThreadId() };
        discovery::watch(id, RESCAN);
        self.bar.icons = Some(platform_win::icons::Cache::new(
            id,
            ICON_READY,
            proof_dir.is_some(),
            proof_dir
                .map(std::path::Path::to_owned)
                .or_else(storage::data_dir),
        ));
    }
    pub fn scan(&mut self) {
        if self.scan.is_some() {
            self.rescan = true;
            return;
        }
        self.scan = Some(worker(
            CATALOG_READY,
            COINIT_APARTMENTTHREADED,
            discovery::discover,
        ))
    }
    pub fn finish_scan(&mut self) {
        if let Some(task) = self.scan.take() {
            if let Ok(data) = task.join() {
                self.dismiss_popup();
                self.bar.install(data);
                self.sync_items();
                self.sync_icons(false)
            }
        }
        if self.rescan {
            self.rescan = false;
            self.scan()
        }
    }
    pub fn sync_icons(&mut self, wait: bool) {
        let Some(cache) = self.bar.icons.as_mut() else {
            return;
        };
        cache.drain(wait);
        // Every display's Dock shows the same pins. The list is built once
        // and each Dock takes a copy: the pictures in it are shared.
        let tiles = self.tiles();
        let changed = self
            .screens
            .iter()
            .filter_map(|s| s.dock.as_ref())
            .any(|(_, dock)| {
                !dock
                    .apps
                    .iter()
                    .map(|a| &a.id)
                    .eq(tiles.iter().map(|a| &a.id))
            });
        if changed {
            // Menus and previews use display indices. Retire them before
            // a closing window can shift another app into that slot.
            if self.popup_owner == popup::Owner::Dock {
                self.dismiss_popup()
            }
            if self.previews.phase.active() || self.previews.open() {
                self.close_preview(true)
            }
            self.ui.assets = true;
        }
        if self.ui.ready {
            self.ui.dirty = true;
        }
        for screen in &mut self.screens {
            if let Some((surface, dock)) = &mut screen.dock {
                dock.set_apps(tiles.clone());
                if wait {
                    dock.update(1., true);
                }
                surface.dirty = true
            }
        }
        self.search.dirty = true;
        if !self.visible {
            self.trim_at = Some(now() + 3.)
        }
    }
    pub fn refresh_windows(&mut self) {
        if self.bar.icons.is_some() {
            self.bar.inventory.correlated_windows =
                discovery::running(&mut self.bar.inventory.apps);
            if self.bar.writable && self.bar.prefs.show_open_apps {
                self.bar.queue_icons()
            }
            self.sync_icons(false);
            // A window opened or closed under an open preview.
            let _ = self.refresh_preview();
        }
    }
    // OLE drag/drop requires an STA. Radio queries and display I/O run on an
    // MTA worker so that the pointer and the switch spring keep responding.
    pub fn change_control(&mut self, i: usize, value: String) {
        if self.control.is_some() || !self.bar.writable {
            return;
        }
        if self.visible && self.bar.selected().and_then(launcher::control) == Some(i) {
            self.bar.remember()
        }
        self.bar.argument = None;
        self.control = Some(worker(CONTROL_READY, COINIT_MULTITHREADED, move || {
            settings::apply(i, &value).is_some()
        }));
    }
    pub fn finish_control(&mut self) {
        let Some(task) = self.control.take() else {
            return;
        };
        if !task.join().unwrap_or(false) {
            self.bar.status = "Unavailable · Open Settings".into();
            self.search.dirty = true;
        }
        self.finish_settings();
        self.read_settings()
    }
    pub fn read_settings(&mut self) {
        if self.settings.is_none() {
            self.settings = Some(worker(
                SETTINGS_READY,
                COINIT_MULTITHREADED,
                settings::hardware,
            ))
        }
    }
    pub fn finish_settings(&mut self) {
        if let Some(task) = self.settings.take() {
            if let Ok((s, n)) = task.join() {
                self.bar.states = s;
                self.bar.network = n;
                let (controls, drawer) = (self.bar.controls(), self.bar.placed(|c| c.drawer));
                for screen in &mut self.screens {
                    if let Some((surface, island)) = &mut screen.notch {
                        island.controls = controls.clone();
                        island.drawer = drawer.clone();
                        surface.dirty = true
                    }
                }
                self.bar.home();
                self.bar.queue_icons();
                self.ui.dirty = true;
                self.search.dirty = true;
            }
        }
    }
    pub fn receive_files(&mut self) {
        let Some(worker) = &self.bar.files else {
            return;
        };
        for (g, rows) in worker.matches.try_iter() {
            if g != self.bar.search.generation {
                continue;
            }
            for row in rows {
                if let (Some(name), Some(path)) = (
                    row.path.file_name().and_then(|s| s.to_str()),
                    row.path.to_str(),
                ) {
                    self.bar.search.add_file(g, name, path, &row.breadcrumb);
                }
            }
            self.search.dirty = true;
        }
        // Keep the web search row under the files that just arrived.
        self.bar.place_web_row();
        self.bar.queue_icons()
    }
    pub fn trim_idle(&mut self) {
        self.trim_at = None;
        if !self.visible && !self.ui.visible() && !self.previews.open() {
            // Pictures made for the Settings page, and the preview card's
            // surfaces, are not needed until either opens again.
            self.icon_urls = Default::default();
            self.suite_urls = Default::default();
            self.wallpaper = None;
            self.assets_sent = (0, 0);
            self.hw = Default::default();
            self.previews.release()
        }
        // The Shelf's pictures are for a Shelf that is open, and the
        // preview pane's for a Search that is.
        if !self.visible {
            self.bar.shelf.drop_preview()
        }
        if !self.shelf_showing() && self.bar.shelf.drop_cells() {
            self.shelf_sync()
        }
        if !self.visible
            && !self.ui.visible()
            && !self.editor.visible()
            && !self.recorder.is_active()
            && !self.moving()
            && Stats::read().is_ok_and(|s| s.ws_mib > 45.)
        {
            // Relinquish cold shell extension and rendering pages only on a quiet desktop.
            unsafe {
                let _ = EmptyWorkingSet(GetCurrentProcess());
            }
        }
    }
}

use std::sync::{
    atomic::{AtomicU64, Ordering},
    mpsc, Arc,
};
pub struct FileWorker {
    epoch: Arc<AtomicU64>,
    requests: mpsc::Sender<(u64, String)>,
    matches: mpsc::Receiver<(u64, Vec<files::Match>)>,
}
impl Drop for FileWorker {
    fn drop(&mut self) {
        self.epoch.store(u64::MAX, Ordering::Release)
    }
}
impl FileWorker {
    pub fn new(p: Preferences) -> Self {
        let (requests, rx) = mpsc::channel::<(u64, String)>();
        let (tx, matches) = mpsc::channel();
        let epoch = Arc::new(AtomicU64::new(0));
        let current = epoch.clone();
        let thread = unsafe { GetCurrentThreadId() };
        std::thread::spawn(move || {
            let mut index = files::Index::default();
            while let Ok((id, term)) = rx.recv() {
                let stale = || current.load(Ordering::Acquire) != id;
                if stale() {
                    continue;
                }
                std::thread::sleep(Duration::from_millis(90));
                if stale() {
                    continue;
                }
                index.search(&p, &term, stale, |batch| {
                    if !stale() && tx.send((id, batch)).is_ok() {
                        unsafe {
                            let _ = PostThreadMessageW(thread, FILES_READY, WPARAM(0), LPARAM(0));
                        }
                    }
                })
            }
        });
        Self {
            epoch,
            requests,
            matches,
        }
    }
    pub fn request(&self, id: u64, q: &str) {
        self.epoch.store(id, Ordering::Release);
        if !q.is_empty() {
            let _ = self.requests.send((id, q.into()));
        }
    }
}
