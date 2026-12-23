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
                self.ui.invalidate_writing();
                if self.ui.visible() {
                    self.ui.dirty = true;
                }
                self.sync_items();
                self.note_front();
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
        let before = (cache.counts.hits, cache.counts.extracted);
        cache.drain(wait);
        let drained = (cache.counts.hits, cache.counts.extracted) != before;
        self.refresh_context_icon(false);
        if self.ui.visible() && drained {
            self.ui.assets = true;
        }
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
        let mut any_dock_changed = false;
        for screen in &mut self.screens {
            if let Some((surface, dock)) = &mut screen.dock {
                if wait || !dock.same_apps(&tiles) {
                    dock.set_apps(tiles.clone());
                    if wait {
                        dock.update(1., true);
                    }
                    surface.dirty = true;
                    any_dock_changed = true;
                }
            }
        }
        if self.ui.visible() && (drained || any_dock_changed || wait) {
            self.ui.dirty = true;
        }
        if drained || any_dock_changed || wait || self.visible {
            self.search.dirty = true;
        }
        if !self.visible {
            self.trim_at = Some(now() + 3.)
        }
    }
    /// Which window is in use, for the marks on the Dock.
    fn note_front(&mut self) {
        let front = unsafe { GetAncestor(GetForegroundWindow(), GA_ROOTOWNER) };
        self.items.brought_forward(front.0 as usize)
    }
    pub fn refresh_windows(&mut self) {
        if self.bar.icons.is_some() {
            self.note_front();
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
            self.bar.status = "Unavailable. Open Settings.".into();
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
                if s != self.bar.states || n != self.bar.network {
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
                    self.ui.dirty = true;
                }
                // A switch among the favourites shows its new state, and a
                // favourite app renamed or removed since the last scan shows
                // its new name: the Hub is rebuilt on every read.
                self.sync_hub();
                // Suggested rows rank by 4-hour time slot and day, so refresh
                // Search's home list even when control states did not change.
                self.bar.home();
                self.bar.queue_icons();
                self.search.dirty = true;
            }
        }
    }
    pub fn receive_files(&mut self) {
        let Some(worker) = &mut self.bar.files else {
            return;
        };
        if !worker.drain(&mut self.bar.search) {
            return;
        }
        self.search.dirty = true;
        // Keep the web search row under the files that just arrived.
        self.bar.place_web_row();
        self.bar.queue_icons()
    }
    /// Nothing moves but the lights of agents at work. They can go on for
    /// hours, and between two of their steps there is time to spare.
    fn quiet(&self) -> bool {
        !self.search.motion
            && !self.menu.motion
            && !self.side.motion
            && self.screens.iter().all(|s| {
                let dock = s.dock.as_ref();
                let notch = s.notch.as_ref();
                !s.edges.moving
                    && dock.is_none_or(|(win, dock)| !win.motion || dock.ambient_badge_only)
                    && notch.is_none_or(|(win, island)| {
                        !win.motion || island.ambient || island.ambient_ear_only
                    })
            })
    }
    pub fn trim_idle(&mut self) {
        self.trim_at = None;
        self.trim_access();
        if !self.visible && !self.ui.visible() && !self.previews.open() {
            // Pictures made for the Settings page, and the preview card's
            // surfaces, are not needed until either opens again.
            self.icon_urls = Default::default();
            self.suite_urls = Default::default();
            self.wallpaper = None;
            self.assets_sent.clear();
            self.hw = Default::default();
            self.previews.release()
        }
        // The Shelf's pictures are for a Shelf that is open, and the
        // preview pane's for a Search that is.
        if !self.visible {
            self.bar.shelf.drop_preview();
            self.bar.shelf.drop_cards();
            if let Some(cache) = &self.search.cache {
                cache.trim_resources();
            }
        }
        if !self.menu.shown {
            if let Some(cache) = &self.menu.cache {
                cache.trim_resources();
            }
        }
        if !self.side.shown {
            if let Some(cache) = &self.side.cache {
                cache.trim_resources();
            }
        }
        if !self.shelf_showing() && self.bar.shelf.drop_cells() {
            self.shelf_sync()
        }
        for screen in &self.screens {
            if let Some((surface, _)) = &screen.dock {
                if let Some(cache) = &surface.cache {
                    cache.trim_resources();
                }
            }
            if let Some((surface, _)) = &screen.notch {
                if let Some(cache) = &surface.cache {
                    cache.trim_resources();
                }
            }
        }
        let _ = release_free_heap();
        if !self.visible
            && !self.ui.visible()
            && !self.editor.visible()
            && !self.recorder.is_active()
            && self.quiet()
            && working_set_mib().is_ok_and(|mib| mib > 45.)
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
    // None closes a query even if the index produced no rows.
    matches: mpsc::Receiver<(u64, Option<Vec<files::Match>>)>,
    pending: Option<u64>,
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
            loop {
                // Release the index while Search is idle. Coalesce bursts
                // without making the last keystroke wait behind older work.
                let req = match rx.recv_timeout(files::CACHE_TTL) {
                    Ok(req) => req,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    Err(mpsc::RecvTimeoutError::Timeout) => {
                        index = files::Index::default();
                        let Ok(req) = rx.recv() else { break };
                        req
                    }
                };
                let (id, term) = rx.try_iter().last().unwrap_or(req);
                let stale = || current.load(Ordering::Acquire) != id;
                if stale() {
                    continue;
                }
                let post = |batch| {
                    if !stale() && tx.send((id, batch)).is_ok() {
                        unsafe {
                            let _ = PostThreadMessageW(thread, FILES_READY, WPARAM(0), LPARAM(0));
                        }
                    }
                };
                index.search(&p, &term, stale, |batch| post(Some(batch)));
                post(None);
            }
        });
        Self {
            epoch,
            requests,
            matches,
            pending: None,
        }
    }
    pub fn request(&mut self, id: u64, q: &str) {
        self.epoch.store(id, Ordering::Release);
        self.pending = (!q.is_empty() && self.requests.send((id, q.into())).is_ok()).then_some(id);
    }
    pub fn searching(&self, id: u64) -> bool {
        self.pending == Some(id)
    }
    fn drain(&mut self, search: &mut search::Search) -> bool {
        let mut changed = false;
        for (id, batch) in self.matches.try_iter() {
            if id != search.generation || self.pending != Some(id) {
                continue;
            }
            changed = true;
            let Some(rows) = batch else {
                self.pending = None;
                continue;
            };
            for row in rows {
                if let (Some(name), Some(path)) = (
                    row.path.file_name().and_then(|s| s.to_str()),
                    row.path.to_str(),
                ) {
                    search.add_file_with_info(
                        id,
                        name,
                        path,
                        &row.breadcrumb,
                        Some(search::FileInfo {
                            bytes: row.bytes,
                            modified_ms: row.modified_ms,
                        }),
                    );
                }
            }
        }
        changed
    }
}

#[test]
fn only_the_current_file_request_can_finish_or_add_results() {
    let (requests, rx) = mpsc::channel();
    let (tx, matches) = mpsc::channel();
    let mut worker = FileWorker {
        epoch: Arc::new(AtomicU64::new(0)),
        requests,
        matches,
        pending: None,
    };
    let mut search = search::Search::new(search::CatalogSnapshot::live(vec![]));
    search.scope = Some(&[search::Kind::File]);
    search.query("draft");
    let id = search.generation;
    let batch = || {
        Some(vec![files::Match {
            path: "C:/Studio/draft.txt".into(),
            breadcrumb: "Studio".into(),
            bytes: 1325,
            modified_ms: Some(42),
        }])
    };
    worker.request(id, "draft");
    tx.send((id - 1, batch())).unwrap();
    tx.send((id - 1, None)).unwrap();
    assert!(!worker.drain(&mut search) && worker.searching(id) && search.hits.is_empty());
    tx.send((id, batch())).unwrap();
    assert!(worker.drain(&mut search) && worker.searching(id));
    assert_eq!(search.hits.len(), 1);
    assert_eq!(
        search
            .entry(search.hits[0].id)
            .unwrap()
            .file_info
            .as_ref()
            .unwrap()
            .bytes,
        1325
    );
    tx.send((id, None)).unwrap();
    assert!(worker.drain(&mut search) && !worker.searching(id));
    search.query("missing");
    worker.request(search.generation, "missing");
    tx.send((search.generation, None)).unwrap();
    assert!(
        worker.drain(&mut search) && search.hits.is_empty() && !worker.searching(search.generation)
    );
    drop(rx);
    worker.request(search.generation, "offline");
    assert!(!worker.searching(search.generation));
}
