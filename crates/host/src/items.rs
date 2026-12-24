//! What the Dock's shortcuts and widgets show, and the work behind them.
//!
//! Nothing here runs on a timer. The Recycle Bin is counted when the shell
//! says it changed and when the pointer arrives on it. The volume is told
//! by Windows. The drives and the network are read once when the pointer
//! arrives on the Storage widget or on This PC. Every read of a disk is of
//! an allowed drive: the failing `D:` is never named.
use super::*;
use live::Worker;
use menu::Card;
use native::*;
use std::path::PathBuf;
use widgets::Widget;

/// Seconds a reported change of the bin waits for the ones that follow it.
/// Deleting a folder is reported once for each file in it.
const BIN_WAIT: f64 = 0.4;
/// The share of the range one notch of the wheel moves the volume.
const WHEEL_STEP: f32 = 0.02;

/// One read of the allowed drives and the network.
#[derive(Clone, Default)]
pub struct System {
    pub drives: Vec<files::Space>,
    pub network: settings::Network,
}
impl System {
    pub fn read() -> Self {
        Self {
            drives: files::space(),
            network: settings::network(),
        }
    }
    /// The network as one line: `Ethernet 2 at 2.5 Gbps`, or what there is.
    pub fn link(&self) -> (String, String) {
        match &self.network.ethernet {
            Some(e) => (e.name.clone(), e.speed.clone()),
            None if self.network.has_wifi => ("Wi-Fi".into(), "Wireless".into()),
            None => ("Network".into(), "Not connected".into()),
        }
    }
}

#[derive(Default)]
pub struct Items {
    /// The interactive shell listens and reads. A proof shows what it is
    /// given, unless it turns this on to measure the listeners at rest.
    pub live: bool,
    open_order: Vec<String>,
    /// The window in use, as the shell's hook last had it.
    front: usize,
    /// Windows that ask for their user and have not been gone to yet.
    asking: Vec<usize>,
    /// What the bin held when last counted.
    pub bin: recycle::Bin,
    watch: Option<recycle::Watch>,
    bin_read: Option<Worker<recycle::Bin>>,
    /// The bin changed again while it was being counted.
    bin_again: bool,
    /// When a reported change is counted.
    pub bin_at: Option<f64>,
    /// Moves to the bin, and emptying it, still running.
    work: Vec<Worker<bool>>,
    volume: Option<volume::Volume>,
    pub level: volume::Level,
    pub system: Option<System>,
    system_read: Option<Worker<System>>,
    /// The item the pointer is on: its display and its id.
    pub over: Option<(usize, String)>,
    pub detail_at: Option<f64>,
    /// The item the card on show is for. The pointer may have left it for
    /// the card itself.
    pub shown: Option<(usize, String)>,
    /// When a card the pointer has left goes away.
    pub leave_at: Option<f64>,
    /// When the pointer last moved over the card or its instrument, and
    /// when the card's scene last took a step.
    pub touched: f64,
    pub stepped: f64,
}
/// Seconds the pointer has to cross from an instrument to its card.
const REACH: f64 = 0.3;
/// Seconds a scene goes on under a pointer that has stopped moving.
const WATCH: f64 = 12.;
impl Items {
    pub fn append_open(
        &mut self,
        tiles: &mut Vec<dock::Tile>,
        apps: &[discovery::Application],
        image: impl Fn(&str) -> Option<std::sync::Arc<Image>>,
    ) {
        let candidates: Vec<_> = apps
            .iter()
            .filter(|a| !a.windows.is_empty() && taskbar::eligible(a))
            .collect();
        self.open_order
            .retain(|id| candidates.iter().any(|a| a.id == *id));
        for a in &candidates {
            if !self.open_order.contains(&a.id) {
                self.open_order.push(a.id.clone())
            }
        }
        let mut divider = !tiles.is_empty()
            && !tiles
                .last()
                .is_some_and(|t| t.spacer() && t.style == SpacerStyle::Divider);
        for id in &self.open_order {
            if tiles.iter().any(|t| t.id == *id) {
                continue;
            }
            let Some(app) = candidates.iter().find(|a| a.id == *id) else {
                continue;
            };
            if divider {
                tiles.push(dock::Tile {
                    id: "open:divider".into(),
                    open_only: true,
                    kind: ItemKind::Spacer,
                    style: SpacerStyle::Divider,
                    ..Default::default()
                });
                divider = false;
            }
            tiles.push(dock::Tile {
                id: id.clone(),
                name: app.name.clone(),
                icon: image(id),
                open_only: true,
                windows: app.windows.len(),
                front: self.in_use(app),
                asks: self.asks(app),
                ..Default::default()
            });
        }
    }
    /// Another window is in use. One that asked for its user has them now.
    pub fn brought_forward(&mut self, window: usize) {
        self.front = window;
        self.asking.retain(|w| *w != window)
    }
    /// A window asks for its user, or has stopped. Whether that is news.
    pub fn ask(&mut self, window: usize, asks: bool) -> bool {
        let known = self.asking.contains(&window);
        if known == asks || asks && window == self.front {
            return false;
        }
        if asks {
            self.asking.push(window)
        } else {
            self.asking.retain(|w| *w != window)
        }
        true
    }
    /// The window in use.
    pub fn front(&self) -> usize {
        self.front
    }
    fn in_use(&self, app: &discovery::Application) -> bool {
        app.windows.iter().any(|w| w.0 == self.front)
    }
    fn asks(&self, app: &discovery::Application) -> bool {
        app.windows.iter().any(|w| self.asking.contains(&w.0))
    }
    /// Whether the shell's listeners are in place, for the proofs.
    pub fn listening(&self) -> (bool, bool) {
        (self.watch.is_some(), self.volume.is_some())
    }
}
#[test]
fn open_apps_stay_ordered_and_leave_the_live_section_when_pinned() {
    let mut items = Items::default();
    let mut apps: Vec<_> = ["A", "B", "C", "Sable", "Bad"]
        .into_iter()
        .map(|name| discovery::Application {
            id: name.into(),
            name: name.into(),
            windows: vec![(1, 1)],
            ..Default::default()
        })
        .collect();
    apps[4].target = r"d:\unsafe.exe".into();
    let mut pins = storage::Pins::default();
    let build = |items: &mut Items, pins: &storage::Pins, apps: &[discovery::Application]| {
        let mut tiles = pins
            .0
            .iter()
            .map(|p| dock::Tile {
                id: p.id.clone(),
                ..Default::default()
            })
            .collect();
        items.append_open(&mut tiles, apps, |_| None);
        tiles
    };
    let first = build(&mut items, &pins, &apps);
    assert!(first.len() == 3 && first.iter().all(|t| t.open_only && !t.spacer()));
    apps.reverse();
    assert!(pins.insert(0, storage::DockItem::app("C", None)));
    let list = build(&mut items, &pins, &apps);
    assert_eq!(
        list.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
        ["C", "open:divider", "A", "B"]
    );
    assert!(!list[0].open_only && list[1].spacer());
    let menu = menu::app_items(&apps[3], true, !list[2].open_only);
    assert!(menu.iter().any(|i| i.label() == "Pin to Dock"));
    assert!(menu.iter().any(|i| i.label() == "New Window"));
    assert!(menu.iter().any(|i| i.label() == "Close Window"));
    // The window in use marks its app, and one that asks marks its own until
    // it is gone to.
    apps[3].windows = vec![(7, 1), (8, 1)];
    items.brought_forward(1);
    assert!(items.ask(8, true) && !items.ask(8, true) && !items.ask(1, true));
    let marks = |list: &[dock::Tile]| list.iter().map(|t| (t.front, t.asks)).collect::<Vec<_>>();
    let which = |id: &str, list: &[dock::Tile]| list.iter().position(|t| t.id == id).unwrap();
    let asking = apps[3].id.clone();
    let list = build(&mut items, &pins, &apps);
    assert_eq!(marks(&list)[which(&asking, &list)], (false, true));
    items.brought_forward(8);
    let list = build(&mut items, &pins, &apps);
    assert_eq!(marks(&list)[which(&asking, &list)], (true, false));
    assert_eq!(list.iter().filter(|t| t.front || t.asks).count(), 1);
    assert!(!items.ask(8, false));
    for app in &mut apps {
        app.windows.clear()
    }
    assert_eq!(build(&mut items, &pins, &apps).len(), 1);
}

pub(super) fn spawn<T: Send + 'static>(
    msg: u32,
    f: impl FnOnce() -> T + Send + 'static,
) -> Worker<T> {
    Worker::start(msg, f).expect("Windows gives no thread")
}
/// The name the Dock shows under the pointer for the bin.
pub fn bin_name(bin: recycle::Bin) -> String {
    if bin.full() {
        format!("Recycle Bin ({})", bin.items)
    } else {
        "Recycle Bin (Empty)".into()
    }
}
pub fn volume_name(level: volume::Level) -> String {
    if !level.present {
        "No output".into()
    } else if level.muted {
        "Muted".into()
    } else {
        format!("Volume {}%", (level.level * 100.).round() as u32)
    }
}
impl App {
    fn pinned(&self, id: &str) -> bool {
        self.bar.pins.position(id).is_some()
    }
    /// Start and stop the listeners to match what the Dock holds. A widget
    /// that is not on the Dock costs nothing.
    pub fn sync_items(&mut self) {
        let live = self.items.live;
        let bin = live && self.pinned(shortcuts::RECYCLE_BIN);
        if bin && self.items.watch.is_none() {
            self.items.watch = recycle::Watch::new(self.search.hwnd(), BIN_NOTIFY);
            self.count_bin()
        } else if !bin {
            self.items.watch = None;
            self.items.bin_at = None
        }
        let volume = live && self.pinned(dock::VOLUME);
        if volume && self.items.volume.is_none() {
            self.items.volume =
                volume::Volume::new(unsafe { GetCurrentThreadId() }, VOLUME_CHANGED);
            self.volume_changed()
        } else if !volume {
            self.items.volume = None
        }
        drop_target::set_full(self.bar.pins.0.len() >= storage::MAX_PINS)
    }
    /// The Dock's tiles, in order, from the pins and what each one shows.
    /// Every display's Dock is handed the same list.
    pub fn tiles(&mut self) -> Vec<dock::Tile> {
        let cache = self.bar.icons.as_ref();
        let image = |id: &str| cache.and_then(|c| c.images.get(id).cloned());
        let playing = self.playing();
        let mut tiles = self
            .bar
            .pins
            .0
            .iter()
            .map(|pin| {
                let mut tile = dock::Tile {
                    id: pin.id.clone(),
                    kind: pin.kind,
                    ..Default::default()
                };
                match pin.kind {
                    ItemKind::App | ItemKind::Folder => {
                        let app = self.bar.inventory.apps.iter().find(|a| a.id == pin.id);
                        tile.name = app.map_or_else(|| "Unavailable".into(), |a| a.name.clone());
                        tile.icon = image(&pin.id);
                        tile.windows = app.map_or(0, |a| a.windows.len());
                        tile.front = app.is_some_and(|a| self.items.in_use(a));
                        tile.asks = app.is_some_and(|a| self.items.asks(a))
                    }
                    ItemKind::Shortcut => {
                        let full = pin.id == shortcuts::RECYCLE_BIN && self.items.bin.full();
                        tile.name = match pin.id.as_str() {
                            shortcuts::RECYCLE_BIN => bin_name(self.items.bin),
                            // The card names it, with the drives under it.
                            shortcuts::THIS_PC => String::new(),
                            id => shortcuts::find(id).map_or("Unavailable", |s| s.name).into(),
                        };
                        tile.icon = full
                            .then(|| image(shortcuts::BIN_FULL))
                            .flatten()
                            .or_else(|| image(&pin.id))
                    }
                    ItemKind::Spacer => tile.style = pin.spacer_style(),
                    ItemKind::Widget => match pin.id.as_str() {
                        dock::VOLUME => {
                            let level = self.items.level;
                            tile.name = volume_name(level);
                            tile.level = level.level;
                            tile.on = level.present && !level.muted
                        }
                        dock::MEDIA => {
                            tile.name = if playing { "Playing" } else { "Paused" }.into();
                            tile.on = playing
                        }
                        _ => {}
                    },
                }
                tile
            })
            .collect();
        if self.items.live && self.bar.writable && self.bar.prefs.show_open_apps {
            self.items
                .append_open(&mut tiles, &self.bar.inventory.apps, image);
        }
        tiles
    }
    pub fn playing(&self) -> bool {
        self.media.player.rate > 0.
    }

    // ---- The Recycle Bin ----

    /// Count the bin on a worker. One count at a time.
    pub fn count_bin(&mut self) {
        self.items.bin_at = None;
        if self.items.bin_read.is_some() {
            self.items.bin_again = true;
            return;
        }
        self.items.bin_read = Some(spawn(BIN_READY, recycle::query))
    }
    /// The shell says something about the bin changed.
    pub fn bin_changed(&mut self) {
        if self.items.watch.is_some() {
            self.items.bin_at = Some(now() + BIN_WAIT)
        }
    }
    /// A count, a move to the bin or an emptying is done.
    pub fn finish_bin(&mut self) {
        let before = self.items.work.len();
        let mut i = 0;
        while i < self.items.work.len() {
            if self.items.work[i].is_finished() {
                let _ = self.items.work.swap_remove(i).join();
            } else {
                i += 1
            }
        }
        if self.items.work.len() != before {
            // What was moved or emptied shows in the next count.
            self.count_bin()
        }
        if self
            .items
            .bin_read
            .as_ref()
            .is_some_and(|t| t.is_finished())
        {
            if let Some(bin) = self.items.bin_read.take().and_then(Worker::join) {
                self.set_bin(bin)
            }
            if std::mem::take(&mut self.items.bin_again) {
                self.count_bin()
            }
        }
    }
    /// Show a count of the bin: its picture, its name and its menu.
    pub fn set_bin(&mut self, bin: recycle::Bin) {
        if bin != self.items.bin {
            self.items.bin = bin;
            self.bar.queue_icons();
            self.sync_icons(false);
            self.ui.dirty = true
        }
    }
    /// Empty the bin of every allowed drive, off the render thread. For whoever
    /// uses Files the engine does that, and only what the page said goes.
    pub fn empty_bin(&mut self) {
        if self.uses_files() {
            return self.bin_empties();
        }
        if !self.bar.writable {
            return;
        }
        self.items.work.push(spawn(BIN_READY, recycle::empty))
    }
    /// Move files dropped on the bin's tile into it. Each path is checked
    /// again on the worker before anything moves. For whoever uses Files that
    /// is a job like any other.
    pub fn recycle(&mut self, paths: Vec<PathBuf>) {
        if !recycle::offered(&paths) {
            return;
        }
        if self.uses_files() {
            return self.bin_takes(paths);
        }
        if !self.bar.writable {
            return;
        }
        self.items.work.push(spawn(BIN_READY, move || {
            recycle::recycle(&paths, HWND::default())
        }))
    }

    // ---- The volume ----

    pub fn volume_changed(&mut self) {
        let Some(volume) = &mut self.items.volume else {
            return;
        };
        let level = volume.level();
        if level != self.items.level {
            self.items.level = level;
            self.sync_icons(false)
        }
    }
    pub fn toggle_mute(&mut self) {
        if let Some(volume) = &mut self.items.volume {
            volume.toggle_mute();
        }
    }
    /// Set the volume, from 0 to 1.
    pub fn set_volume(&mut self, to: f32) {
        if let Some(volume) = &mut self.items.volume {
            let now = volume.level().level;
            volume.nudge(to - now);
        }
    }
    /// The wheel over the volume widget.
    pub fn nudge_volume(&mut self, notches: f32) {
        if let Some(volume) = &mut self.items.volume {
            volume.nudge(notches * WHEEL_STEP);
        }
    }

    // ---- Storage and the network ----

    /// Read the allowed drives and the network once, on a worker.
    pub fn read_system(&mut self) {
        if self.items.system_read.is_none() && self.items.live {
            self.items.system_read = Some(spawn(SYSTEM_READY, System::read))
        }
    }
    pub fn finish_system(&mut self) {
        if !self
            .items
            .system_read
            .as_ref()
            .is_some_and(|t| t.is_finished())
        {
            return;
        }
        if let Some(system) = self.items.system_read.take().and_then(Worker::join) {
            self.items.system = Some(system);
            self.desk.stale(WidgetKind::Storage);
            // Show it if the pointer is still where it was asked from.
            if let Some((s, id)) = self
                .items
                .over
                .clone()
                .filter(|(_, id)| matches!(id.as_str(), shortcuts::THIS_PC | dock::SYSTEM))
            {
                let _ = self.show_card(s, &id);
            }
        }
    }
    /// Collect finished work without waiting for its message, as the
    /// proofs do: they read window messages only.
    pub fn poll_items(&mut self) {
        self.finish_bin();
        self.finish_system();
        self.volume_changed()
    }

    // ---- The pointer ----

    pub fn show_due_detail(&mut self, t: f64) -> Result<()> {
        if self.items.leave_at.is_some_and(|deadline| deadline <= t) {
            self.hide_card()
        }
        if self.card_due().is_some_and(|due| due <= t) {
            self.renew_card()
        }
        if self.items.detail_at.is_some_and(|deadline| deadline <= t) {
            self.items.detail_at = None;
            if self.bar.prefs.dock_widget_hover == DockWidgetHover::Detail {
                if let Some((s, id)) =
                    self.items.over.clone().filter(|(s, id)| {
                        *s < self.screens.len() && dock::instrument_of(id).is_some()
                    })
                {
                    self.show_card(s, &id)?;
                }
            }
        }
        Ok(())
    }

    /// The pointer came onto an item, or left the one it was on.
    pub fn hover_item(&mut self, s: usize, id: Option<String>) -> Result<()> {
        let over = id.map(|id| (s, id));
        if over.is_some() {
            self.items.touched = now()
        }
        if self.items.over == over {
            return Ok(());
        }
        self.items.over = over;
        self.items.detail_at = None;
        if self.card.as_ref().is_some_and(Card::reachable) {
            if self.items.over.is_none() {
                // It may be on its way up to the card.
                self.items.leave_at = Some(now() + REACH);
                return Ok(());
            }
            if self.items.over == self.items.shown {
                // Back from the card to the instrument it hangs from.
                self.items.leave_at = None;
                return Ok(());
            }
        }
        self.hide_card();
        let Some((s, id)) = self.items.over.clone() else {
            return Ok(());
        };
        match id.as_str() {
            id if dock::instrument_of(id).is_some()
                && self.bar.prefs.dock_widget_hover == DockWidgetHover::Detail =>
            {
                self.items.detail_at =
                    Some(now() + self.bar.prefs.dock_widget_delay_ms as f64 / 1000.);
            }
            shortcuts::RECYCLE_BIN if self.items.live => self.count_bin(),
            shortcuts::THIS_PC | dock::SYSTEM => {
                // What was read last shows at once, and is read again.
                self.show_card(s, &id)?;
                self.read_system()
            }
            _ => {}
        }
        Ok(())
    }
    /// A click on a shortcut or a widget.
    pub fn item_click(&mut self, id: &str) -> Result<()> {
        match id {
            dock::VOLUME => self.toggle_mute(),
            dock::MEDIA => self.media(1),
            dock::SYSTEM => {
                self.read_system();
                self.show_card(self.dock_at, id)?
            }
            shortcuts::SHOW_DESKTOP => {
                shortcuts::toggle_desktop();
            }
            id => {
                let target = shortcuts::find(id).and_then(|s| s.target());
                // A proof opens nothing.
                if self.bar.writable && !target.is_some_and(|t| launch(&t, "")) {
                    self.bar.status = "Unable to open on this PC".into()
                }
            }
        }
        Ok(())
    }
    /// The card for an item on display `s`, from what the shell knows now.
    fn card(&self, s: usize, id: &str) -> Option<Card> {
        let p = &self.bar.prefs;
        let chrome = (s, menu::CHROME);
        if let Some(kind) = dock::instrument_of(id) {
            let about = match kind {
                // The clock knows the time. Its card tells the day.
                WidgetKind::Clock => WidgetKind::Calendar,
                kind => kind,
            };
            let shown = p.dock_instruments().any(|k| k == kind);
            return shown.then(|| Card::of(about, &self.sources(), chrome));
        }
        if !matches!(id, shortcuts::THIS_PC | dock::SYSTEM) {
            return None;
        }
        let system = self.items.system.as_ref()?;
        let index = self.screens[s].dock().suite_count() + self.bar.pins.position(id)?;
        if id == shortcuts::THIS_PC {
            // This PC speaks of its drives alone.
            return (!system.drives.is_empty())
                .then(|| Card::new(Widget::this_pc(menu::WIDTH, &self.sources()), (s, index)));
        }
        Some(Card::of(WidgetKind::Storage, &self.sources(), (s, index)))
    }
    /// Hang the card above its tile. It takes no pointer and no focus.
    pub fn show_card(&mut self, s: usize, id: &str) -> Result<()> {
        if self.popup.is_some() || self.screens[s].dock.is_none() {
            return Ok(());
        }
        let Some(mut card) = self.card(s, id) else {
            return Ok(());
        };
        if let Some(mut old) = self
            .card
            .take_if(|old| old.at == card.at && old.widget.kind == card.widget.kind)
        {
            // The same card with fresh numbers: no second entrance, and
            // nothing the pointer rests on is let go.
            old.widget.renew(&self.sources());
            card = old
        }
        card.due = now() + card.widget.due() + 0.01;
        let h = card.height();
        if let Some(kind) = dock::instrument_of(id) {
            self.place_popup_at(s, self.screens[s].dock().utility_anchor(kind), h)
        } else {
            self.place_popup(s, card.at.1, h);
        }
        card.x = menu::PAD;
        card.y = menu::PAD;
        self.exiting_popup = None;
        self.exiting_card = None;
        self.card = Some(card);
        // Fresh numbers on a card that is up are no reason to start its
        // scene again: only the pointer is.
        let shown = Some((s, id.to_owned()));
        if self.items.shown != shown {
            self.items.shown = shown;
            self.items.touched = now()
        }
        self.paint_popup(1. / 165.)?;
        self.menu.show_quiet();
        Ok(())
    }
    /// The pointer is at (x, y) of the menu's window while a card is in it,
    /// or has left the window.
    pub fn card_pointer(&mut self, at: Option<(f32, f32)>) {
        let Some(card) = self.card.as_mut().filter(|c| c.reachable()) else {
            return;
        };
        self.items.touched = now();
        self.items.leave_at = at.is_none().then_some(self.items.touched + REACH);
        self.menu.dirty |= card.point(at);
    }
    /// The button went down or came up on the card on show.
    pub fn card_click(&mut self, at: (f32, f32), down: bool) -> Result<()> {
        let Some(card) = self.card.as_mut().filter(|c| c.reachable()) else {
            return Ok(());
        };
        let action = card.click(at, down);
        let kind = card.widget.kind;
        self.menu.dirty = true;
        let Some(action) = action else {
            return Ok(());
        };
        self.widget_action(kind, action)?;
        // What it asked for shows on it at once.
        self.renew_card();
        Ok(())
    }
    /// A screen reader pressed something on the card or on the widget in this
    /// window.
    pub fn widget_press(&mut self, hwnd: HWND, action: widgets::Action) -> Result<()> {
        if let Some((widget, ..)) = self.desk.shown(hwnd) {
            return self.widget_action(widget.kind, action);
        }
        let Some(kind) = self.card.as_ref().map(|c| c.widget.kind) else {
            return Ok(());
        };
        self.widget_action(kind, action)?;
        self.renew_card();
        Ok(())
    }
    /// Give the card on show what the shell knows now.
    pub fn renew_card(&mut self) {
        let Some(mut card) = self.card.take() else {
            return;
        };
        let t = now();
        if card.widget.kind == WidgetKind::System {
            self.desk.vitals.read(t);
        }
        self.menu.dirty |= card.widget.renew(&self.sources());
        card.due = t + card.widget.due() + 0.01;
        self.card = Some(card)
    }
    /// When the card on show has something else to say.
    pub fn card_due(&self) -> Option<f64> {
        self.card
            .as_ref()
            .map(|c| c.due)
            .filter(|due| due.is_finite())
    }
    /// When the scene of the card on show takes its next step. None while
    /// nothing on it moves by itself, and once the pointer has rested for a
    /// while: the scene then stands as it is.
    pub fn scene_at(&self) -> Option<f64> {
        let card = self.card.as_ref().filter(|_| self.menu.shown)?;
        (card.widget.lit() && !self.reduce && self.items.stepped - self.items.touched < WATCH)
            .then(|| self.items.stepped + 1. / self.bar.prefs.light_steps())
    }
    /// Move the scene on if its step is due. True when it moved.
    pub fn step_scene(&mut self) -> bool {
        let t = now();
        if self.scene_at().is_none_or(|at| at > t + 0.001) {
            return false;
        }
        // A card just opened has no last step to count from.
        let dt = (t - self.items.stepped).clamp(0., 0.1);
        self.items.stepped = t;
        if let Some(card) = &mut self.card {
            card.widget.light(dt as f32)
        }
        true
    }
    pub fn hide_card(&mut self) {
        self.items.leave_at = None;
        self.items.shown = None;
        if let Some(card) = self.card.take() {
            self.exiting_card = Some(card);
            self.menu.dirty = true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The card and the bin never name the excluded drive, and what the
    /// Dock says of each is what was read.
    #[test]
    fn items_never_show_the_excluded_drive() {
        let read = System::read();
        assert!(!read.drives.is_empty());
        for d in &read.drives {
            assert!(files::drive_root(&d.root));
            assert!(!d.label().eq_ignore_ascii_case("D:"), "{}", d.label());
            assert!(d.total >= d.free)
        }
        // A read that somehow held D: could still only come from `space`,
        // which asks about nothing `drive_root` refuses.
        assert!(files::space_of(std::path::Path::new(r"D:\")).is_none());
        assert!(files::space_of(std::path::Path::new(r"d:\")).is_none());
        let system = System {
            drives: vec![
                files::Space {
                    root: r"C:\".into(),
                    free: 120 << 30,
                    total: 480 << 30,
                },
                files::Space {
                    root: r"E:\".into(),
                    free: 1 << 40,
                    total: 2 << 40,
                },
            ],
            network: settings::Network {
                has_wifi: false,
                ethernet: Some(settings::EthernetInfo {
                    name: "Ethernet 2".into(),
                    connected: true,
                    speed: "2.5 Gbps".into(),
                }),
            },
        };
        assert_eq!(system.link(), ("Ethernet 2".into(), "2.5 Gbps".into()));
        assert_eq!(system.drives[0].label(), "C:");
        assert_eq!(system.drives[0].used(), 0.75);
        // This PC lists the drives alone, so its card is the shorter one.
        let prefs = Preferences::default();
        let blank = widgets::Blank::default();
        let s = widgets::Sources {
            drives: Some(&system),
            ..blank.sources(&prefs, widgets::when::now())
        };
        let all = Card::of(WidgetKind::Storage, &s, (0, 0));
        let own = Card::new(Widget::this_pc(menu::WIDTH, &s), (0, 0));
        assert_eq!(all.height() - own.height(), 32.);
        assert!(!all.reachable() && !own.reachable());
        assert_eq!(
            System::default().link(),
            ("Network".into(), "Not connected".into())
        );
        // The bin is counted on the allowed drives only.
        assert!(recycle::roots()
            .iter()
            .all(|r| files::drive_root(r) && !r.to_string_lossy().starts_with('D')));
        assert_eq!(bin_name(recycle::Bin::default()), "Recycle Bin (Empty)");
        assert_eq!(
            bin_name(recycle::Bin {
                items: 24,
                bytes: 9
            }),
            "Recycle Bin (24)"
        );
        // The Dock's name chip holds 21 characters.
        assert!(
            bin_name(recycle::Bin {
                items: 123456,
                bytes: 0
            })
            .chars()
            .count()
                <= 21
        );
        assert_eq!(
            volume_name(volume::Level {
                level: 0.42,
                muted: false,
                present: true
            }),
            "Volume 42%"
        );
        assert_eq!(
            volume_name(volume::Level {
                level: 0.42,
                muted: true,
                present: true
            }),
            "Muted"
        );
        // Dropped paths on the excluded drive are refused before any I/O.
        assert!(!recycle::offered(&[PathBuf::from(r"D:\Old\file.txt")]));
        assert!(!recycle::offered(&[
            PathBuf::from(r"C:\Temp\a.txt"),
            PathBuf::from(r"d:\b.txt")
        ]));
        assert!(!recycle::offered(&[PathBuf::from(r"C:\")]));
        assert!(recycle::offered(&[PathBuf::from(r"C:\Temp\a.txt")]))
    }
}
