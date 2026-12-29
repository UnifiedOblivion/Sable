use super::*;
use native::*;
use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
/// Seconds the Docks wait for the first look at the installed apps. It takes
/// about one on a busy PC, and more while Windows itself is starting.
const APPS_WAIT: f64 = 4.;
/// Work on a thread of its own. What it came to is there before the message
/// that says so: the pass the message wakes always finds it. A thread's own
/// end comes a moment later, and was missed until something else woke the
/// loop.
pub struct Worker<T> {
    result: Arc<Mutex<Option<T>>>,
    thread: std::thread::JoinHandle<()>,
}
impl<T: Send + 'static> Worker<T> {
    pub fn start(msg: u32, f: impl FnOnce() -> T + Send + 'static) -> std::io::Result<Self> {
        let id = unsafe { GetCurrentThreadId() };
        let result = Arc::new(Mutex::new(None));
        let slot = result.clone();
        let thread = std::thread::Builder::new().spawn(move || {
            let done = f();
            *slot.lock().unwrap() = Some(done);
            unsafe {
                let _ = PostThreadMessageW(id, msg, WPARAM(0), LPARAM(0));
            }
        })?;
        Ok(Self { result, thread })
    }
    pub fn is_finished(&self) -> bool {
        self.thread.is_finished() || self.result.lock().unwrap().is_some()
    }
    /// What it came to, waited for if need be. Nothing if it failed.
    pub fn join(self) -> Option<T> {
        if !self.is_finished() {
            let _ = self.thread.join();
        }
        let done = self.result.lock().unwrap().take();
        done
    }
}
/// Keep the code of Windows' own components loaded until the process ends.
/// What makes them is kept from its first use on, for every thread. Once the
/// last thread left COM, Windows unloaded that code, and the next worker to
/// ask ran into nothing: a crash.
pub fn keep_components() {
    static KEPT: std::sync::Once = std::sync::Once::new();
    KEPT.call_once(|| {
        let _ = unsafe { CoIncrementMTAUsage() };
    })
}
pub fn worker<T: Send + 'static>(
    msg: u32,
    mode: COINIT,
    f: impl FnOnce() -> T + Send + 'static,
) -> Worker<T> {
    items::spawn(msg, move || unsafe {
        let initialized = CoInitializeEx(None, mode).is_ok();
        let result = f();
        if initialized {
            CoUninitialize()
        }
        result
    })
}
/// Start watching before enumerating, on the same apartment that will look
/// through the Start menu. Even finding its two folders can take time.
pub(super) fn first_scan() -> Worker<discovery::Inventory> {
    let id = unsafe { GetCurrentThreadId() };
    worker(CATALOG_READY, COINIT_APARTMENTTHREADED, move || {
        discovery::watch(id, RESCAN);
        discovery::discover()
    })
}
pub(super) fn icons(proof_dir: Option<&std::path::Path>) -> platform_win::icons::Cache {
    platform_win::icons::Cache::new(
        unsafe { GetCurrentThreadId() },
        ICON_READY,
        proof_dir.is_some(),
        proof_dir
            .map(std::path::Path::to_owned)
            .or_else(storage::data_dir),
    )
}
impl App {
    pub fn watch(&mut self, proof_dir: Option<&std::path::Path>) {
        discovery::watch(unsafe { GetCurrentThreadId() }, RESCAN);
        self.bar.icons = Some(icons(proof_dir));
    }
    /// The interactive scan starts before the saved layout makes the bar
    /// writable. Count the time spent building it towards the same limit.
    pub(super) fn take_first_scan(&mut self, scan: Worker<discovery::Inventory>, started: f64) {
        self.scan = Some(scan);
        self.apps_by = Some(started + APPS_WAIT);
    }
    pub fn scan(&mut self) {
        if self.scan.is_some() {
            self.rescan = true;
            return;
        }
        // A sample is drawn as it is, and waits for nothing.
        if self.bar.writable {
            self.apps_by.get_or_insert_with(|| now() + APPS_WAIT);
        }
        self.scan = Some(worker(
            CATALOG_READY,
            COINIT_APARTMENTTHREADED,
            discovery::discover,
        ))
    }
    /// The first look at the installed apps is still on its way. The Dock
    /// comes in once it holds them and not before, with the few programs that
    /// happen to be open. Windows' own taskbar is hidden meanwhile, so where
    /// that look takes long the Dock comes without them.
    pub fn awaits_apps(&self) -> bool {
        self.apps_by.is_some_and(|at| now() < at)
    }
    pub fn finish_scan(&mut self) {
        if self.awaits_apps() {
            // Whatever came of it, the Docks need not wait any longer.
            self.apps_by = Some(0.);
            for s in &mut self.screens {
                s.edges.moving = true
            }
        }
        if let Some(task) = self.scan.take() {
            if let Some(data) = task.join() {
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
        self.deed_pictures();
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
    /// Take what the workers have finished, once a pass. The message that
    /// says so only wakes the loop. One lost to a loop of Windows' own left
    /// its worker counted as busy for good: no settings read again, no
    /// switch that turns, no new app found. And one that came late, after
    /// its work was taken, waited here for the next worker to end.
    pub fn collect(&mut self) {
        fn done<T: Send + 'static>(task: &Option<Worker<T>>) -> bool {
            task.as_ref().is_some_and(|t| t.is_finished())
        }
        if done(&self.settings) {
            self.finish_settings()
        }
        if done(&self.control) {
            self.finish_control()
        }
        if done(&self.scan) {
            self.finish_scan()
        }
        if done(&self.agents.dispatch) {
            self.dispatched()
        }
        self.poll_hardware();
        self.finish_acts();
        self.finish_quits();
        self.finish_bin();
        self.finish_system();
        self.poll_tray();
        self.poll_weather()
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
        // A reading that began before the switch turned shows it as it was,
        // and is not waited for.
        self.settings = None;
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
            if let Some((s, n)) = task.join() {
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
        self.search.dirty |= self.bar.check_destination();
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
            && !self.sliding()
            && self.screens.iter().all(|s| {
                let dock = s.dock.as_ref();
                let notch = s.notch.as_ref();
                dock.is_none_or(|(win, dock)| !win.motion || dock.ambient_badge_only)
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
    mpsc, Arc, Mutex,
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

/// The loop wakes for the message that a worker is done, takes what is done
/// and sleeps again. So the work is done by the time the message is there.
#[test]
fn a_message_finds_its_own_work_done() {
    // A thread has no queue until it asks for a message, and one sent before
    // that is lost. The shell's own thread has windows by then.
    unsafe {
        let _ = PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE);
    }
    for i in 0..300 {
        let work = items::spawn(SETTINGS_READY, move || i);
        let mut m = MSG::default();
        unsafe {
            let _ = GetMessageW(&mut m, None, SETTINGS_READY, SETTINGS_READY);
        }
        assert!(work.is_finished(), "{i}");
        assert_eq!(work.join(), Some(i));
    }
}
/// What a worker used is used again after every thread has left COM. Here
/// that is the end of a test, in the shell it is the moment it closes.
#[test]
fn a_component_outlives_the_last_apartment() {
    let turns = || {
        worker(WM_NULL, COINIT_MULTITHREADED, || {
            windows::Devices::Radios::Radio::GetRadiosAsync().is_ok()
        })
        .join()
        .unwrap()
    };
    let first = {
        let _com = events::Apartment::enter();
        let _app = App::new(false).unwrap();
        turns()
    };
    assert_eq!(turns(), first);
}
/// A Windows menu, a drag or a question runs a loop of its own, and drops
/// what the workers say meanwhile. What they did is taken all the same, and
/// a display change asked for in that time is laid out.
#[test]
fn what_a_loop_of_windows_own_dropped_is_not_lost() {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() }
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    let _com = Com;
    // What such a loop does with a message that names no window.
    let drop_messages = || unsafe {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&m);
        }
    };
    let mut app = App::new(false).unwrap();
    native::reflowed();
    app.settings = Some(worker(SETTINGS_READY, COINIT_MULTITHREADED, || {
        Default::default()
    }));
    app.control = Some(worker(CONTROL_READY, COINIT_MULTITHREADED, || true));
    app.scan = Some(worker(CATALOG_READY, COINIT_MULTITHREADED, || {
        Default::default()
    }));
    unsafe {
        SendMessageW(app.search.hwnd(), WM_DISPLAYCHANGE, None, None);
    }
    let end = now() + 10.;
    let running = |app: &App| {
        app.settings.as_ref().is_some_and(|t| !t.is_finished())
            || app.control.as_ref().is_some_and(|t| !t.is_finished())
            || app.scan.as_ref().is_some_and(|t| !t.is_finished())
    };
    while running(&app) && now() < end {
        std::thread::sleep(Duration::from_millis(1))
    }
    drop_messages();
    let layouts = app.layouts;
    let t = now();
    app.due(t).unwrap();
    // A switch that has turned is read again, by a new worker.
    assert!(app.control.is_none() && app.scan.is_none());
    app.due(t + REFLOW_WAIT + 0.1).unwrap();
    assert_eq!(app.layouts, layouts + 1);
    // The next change is heard as well.
    assert!(!native::reflow_owed());
}
/// A Dock with nothing in it but a program that happens to be open is a thin
/// stub. It is not seen until the first look at the installed apps is done,
/// and then slides in with them.
#[test]
fn the_dock_comes_in_with_its_apps() {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap() }
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    let _com = Com;
    let mut app = App::new(false).unwrap();
    app.bar.prefs.dock_visibility = platform_win::preferences::DockVisibility::Always;
    let one = |id: &str| discovery::Application {
        id: id.into(),
        name: id.into(),
        source: "Start Menu",
        ..Default::default()
    };
    app.bar.inventory.apps = vec![one("open")];
    for s in &mut app.screens {
        s.dock = None
    }
    let found = vec![one("open"), one("pinned")];
    let scan = worker(CATALOG_READY, COINIT_MULTITHREADED, || {
        discovery::Inventory {
            apps: found,
            ..Default::default()
        }
    });
    let started = now();
    assert!(!app.bar.writable);
    app.take_first_scan(scan, started);
    assert_eq!(app.apps_by, Some(started + APPS_WAIT));
    app.layout().unwrap();
    let s = app.dock_at;
    // A sample keeps still at the edges of the screen, and saves nothing.
    let tick = |app: &mut App| {
        app.bar.writable = true;
        app.edge_tick(1. / 60.).unwrap();
        app.bar.writable = false
    };
    tick(&mut app);
    let dock = |app: &App| (app.screens[s].dock_visible(), app.screens[s].edges.moving);
    assert_eq!(dock(&app), (false, false));
    app.finish_scan();
    assert!(app.scan.is_none() && app.bar.inventory.apps.len() == 2);
    tick(&mut app);
    assert_eq!(dock(&app), (true, true));
    let first = app.screens[s].edges.bottom.x;
    assert!(first > 0. && first < 1.);
    // One made later, on a display that was just plugged in, is there at once.
    let again = |app: &mut App| {
        app.screens[s].dock = None;
        app.screens[s].edges = Default::default();
        app.layout().unwrap();
        app.screens[s].edges.bottom.x
    };
    assert_eq!(again(&mut app), 1.);
    // Whoever goes to the Dock with the keyboard sees where they are.
    app.apps_by = Some(now() + 60.);
    assert_eq!(again(&mut app), 0.);
    tick(&mut app);
    assert_eq!(dock(&app), (false, false));
    app.screens[s].edges.keyed = true;
    tick(&mut app);
    assert_eq!(dock(&app), (true, true));
    // A look that never ends keeps the Dock away for so long and no longer,
    // and the loop wakes for it.
    let t = now();
    app.apps_by = Some(t + 0.5);
    assert_eq!(again(&mut app), 0.);
    assert!(app.patience(t, 60., None) <= 0.5);
    app.apps_by = Some(t);
    tick(&mut app);
    assert_eq!(dock(&app), (true, true))
}
/// The proofs draw a sample that nothing brings in or out, and measure it once
/// it has come to rest.
#[test]
fn a_sample_does_not_wait_for_its_apps() {
    let _com = events::Apartment::enter();
    let mut app = App::new(false).unwrap();
    for s in &mut app.screens {
        s.edges.moving = false
    }
    app.scan();
    assert!(!app.awaits_apps());
    app.finish_scan();
    assert!(app.screens.iter().all(|s| !s.edges.moving))
}
