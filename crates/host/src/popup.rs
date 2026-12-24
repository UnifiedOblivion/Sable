use super::*;
use launcher::keys;
use menu::{Action, Item, Menu, Page, CHROME, PAD, WIDTH};
/// What the open menu is for. Its rows are carried out on that.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Owner {
    /// A Dock tile, or the Dock itself.
    #[default]
    Dock,
    /// A Shelf item, by its id.
    Shelf(u64),
    /// A pinned capture, by its window.
    Pin(isize),
    Strip,
    Shortcut(usize),
    /// A widget on the desktop, by its id.
    Widget(u32),
}
// Preserve the shared control order unless the user explicitly promotes a
// new control in a full strip. Hiding a control affects only the Notch.
fn change_strip(rows: &mut Vec<render::Placement>, id: render::ControlId, show: bool, full: bool) {
    if let Some(index) = rows.iter().position(|r| r.id == id) {
        rows[index].notch = show;
        if show && full {
            let row = rows.remove(index);
            rows.insert(0, row)
        }
    }
}
#[test]
fn customize_quick_strip_preserves_other_placements() {
    use render::ControlId::*;
    let mut rows = render::default_controls();
    let original = rows.clone();
    change_strip(&mut rows, DarkMode, true, true);
    assert!(rows[0].id == DarkMode && rows[0].notch);
    change_strip(&mut rows, Volume, false, true);
    assert!(!rows.iter().find(|c| c.id == Volume).unwrap().notch);
    for row in rows {
        let old = original.iter().find(|c| c.id == row.id).unwrap();
        assert_eq!((old.search, old.drawer), (row.search, row.drawer))
    }
}
#[test]
fn dock_weather_can_be_restored_without_the_clock() -> Result<()> {
    struct Com;
    impl Drop for Com {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? }
    let _com = Com;
    let mut app = App::new(false)?;
    let choose = |app: &mut App, x: f32, show: bool| -> Result<()> {
        app.dock_mut().pointer(x, dock::FLOOR - 12.);
        assert!(app.dock().index().is_none());
        app.prepare_surface_popup(x)?;
        let popup = app.popup.as_mut().unwrap();
        popup.selected = popup
            .rows
            .iter()
            .position(|r| r.action == Action::SetDockWeather(show))
            .expect("weather visibility on the Dock menu");
        let label = if show { "Show Weather" } else { "Hide Weather" };
        assert_eq!(popup.rows[popup.selected].label(), label);
        app.popup_action()?;
        assert!(app.popup.is_none());
        assert_eq!(app.bar.prefs.show_weather, show);
        app.dock_mut().update(1., true);
        Ok(())
    };
    for (clock, notch) in [(false, false), (false, true), (true, false), (true, true)] {
        app.patch_settings(serde_json::json!({
            "show_clock": clock, "show_weather": true, "notch_sky": notch, "notch_temp": false,
            "weather_location": "Berlin", "temperature_unit": "Celsius"
        }))?;
        app.dock_mut().update(1., true);
        let weather = app.dock().utility_anchor(WidgetKind::Weather);
        assert_eq!(app.dock().utility_at(weather), Some(WidgetKind::Weather));
        choose(&mut app, weather, false)?;
        assert_eq!(app.dock().utility_width() > 0., clock);
        assert_eq!(app.weather.reading.is_some(), notch);
        // With no instruments left, the Dock's outer margin still answers.
        let restore = if clock {
            app.dock().utility_anchor(WidgetKind::Clock)
        } else {
            app.dock().layout().left + 4.
        };
        choose(&mut app, restore, true)?;
        let weather = app.dock().utility_anchor(WidgetKind::Weather);
        assert_eq!(app.dock().utility_at(weather), Some(WidgetKind::Weather));
        assert_eq!(app.bar.prefs.show_clock, clock);
        assert_eq!(app.bar.prefs.notch_sky, notch);
        assert_eq!(app.bar.prefs.weather_location, "Berlin");
        assert_eq!(app.bar.prefs.temperature_unit, TemperatureUnit::Celsius);
    }
    Ok(())
}
impl App {
    pub fn shortcut_menu(&mut self, slot: usize) -> Result<()> {
        if !self.bar.writable {
            return Ok(());
        }
        let point = self.menu_point().unwrap_or_default();
        self.show_menu_at(
            menu::hub_shortcut_items(&self.bar.prefs.hub_items, slot),
            Owner::Shortcut(slot),
            point.x,
            point.y,
        )
    }
    pub fn strip_menu(&mut self) -> Result<()> {
        if !self.bar.writable {
            return Ok(());
        }
        let choices: Vec<_> = self
            .bar
            .prefs
            .controls
            .iter()
            .map(|c| c.id)
            .filter(|&id| self.bar.network.available(&self.bar.states, id).is_some())
            .collect();
        let shown: Vec<_> = self
            .bar
            .prefs
            .controls
            .iter()
            .filter(|c| c.notch && choices.contains(&c.id))
            .take(3)
            .map(|c| c.id)
            .collect();
        let point = self.menu_point().unwrap_or_default();
        self.show_menu_at(
            menu::strip_items(&choices, &shown),
            Owner::Strip,
            point.x,
            point.y,
        )
    }
    pub fn dismiss_popup(&mut self) {
        if let Some(m) = self.popup.take() {
            self.exiting_popup = Some(m);
            self.menu.dirty = true;
        }
    }
    /// Place the menu's window above display `s`'s Dock, centred on `x` in
    /// the Dock's own coordinates, with room for a card `height` tall.
    pub fn place_popup_at(&mut self, s: usize, x: f32, height: f32) {
        let work = self.screens[s].work;
        let Some((surface, dock)) = &self.screens[s].dock else {
            return;
        };
        let (b, from) = (surface.bounds, surface.scale);
        let scale = from
            .min((work.right - work.left) as f32 / (WIDTH + 2. * PAD))
            .min((work.bottom - work.top) as f32 / (height + 2. * PAD));
        let w = ((WIDTH + 2. * PAD) * scale).round() as i32;
        let h = ((height + 2. * PAD) * scale).round() as i32;
        let mid = b.left + (x * from).round() as i32;
        let left = (mid - w / 2).clamp(work.left, (work.right - w).max(work.left));
        // Sit just above the panel, whatever the icon size makes its height.
        let gap = dock.layout().top - 14.;
        let top = (b.top + (gap * from + PAD * scale) as i32 - h)
            .clamp(work.top, (work.bottom - h).max(work.top));
        self.menu.scale = scale;
        self.menu.bounds = RECT {
            left,
            top,
            right: left + w,
            bottom: top + h,
        }
    }
    /// Place the menu's window above tile `i` of display `s`'s Dock.
    pub fn place_popup(&mut self, s: usize, i: usize, height: f32) {
        let x = self.screens[s].dock.as_ref().map_or(0., |d| d.1.center(i));
        self.place_popup_at(s, x, height)
    }
    /// The rows of the menu for tile `i`, and the count its first row shows.
    fn tile_rows(&self, i: usize) -> Option<(Vec<Item>, usize)> {
        let slot = self.dock().suite_slot_at(i);
        if slot == Some(0) {
            let keys = &self.voice_keys;
            return Some((menu::voice_items([&keys[0], &keys[1]]), 0));
        }
        if slot == Some(1) {
            let keys = &self.capture_keys;
            return Some((
                menu::capture_items([&keys[0], &keys[1], &keys[2], &keys[3], &keys[4]]),
                0,
            ));
        }
        if let Some(tool) = slot {
            return Some((menu::suite_items(tool), 0));
        }
        let tile = self.dock().apps.get(i - self.dock().suite_count())?;
        if tile.open_only && tile.spacer() {
            return None;
        }
        Some(match tile.kind {
            ItemKind::App | ItemKind::Folder => {
                let a = self.bar.inventory.apps.iter().find(|a| a.id == tile.id);
                let mut rows = menu::app_items(
                    a.unwrap_or(&discovery::Application::default()),
                    true,
                    !tile.open_only,
                );
                rows.push(menu::add_app());
                (rows, tile.windows)
            }
            ItemKind::Shortcut => {
                let shortcut = shortcuts::find(&tile.id);
                let bin = (tile.id == shortcuts::RECYCLE_BIN).then(|| self.items.bin.full());
                let opens = tile.id == shortcuts::SHOW_DESKTOP
                    || shortcut.is_some_and(|s| s.target().is_some());
                (
                    menu::shortcut_menu(shortcut.map_or("Shortcut", |s| s.name), bin, opens),
                    0,
                )
            }
            ItemKind::Spacer => (menu::spacer_menu(tile.style == SpacerStyle::Divider), 0),
            ItemKind::Widget => (
                match tile.id.as_str() {
                    dock::VOLUME => menu::volume_menu(self.items.level.muted),
                    dock::MEDIA => menu::media_menu(self.playing()),
                    _ => menu::system_menu(),
                },
                0,
            ),
        })
    }
    /// The rows of another page of the open menu.
    fn page_rows(&self, page: Page) -> Vec<Item> {
        let pinned = |id: &str| self.bar.pins.position(id).is_some();
        match page {
            Page::Shortcuts => menu::shortcut_items(pinned),
            Page::Widgets => menu::widget_items(pinned),
            Page::ConfirmEmpty => menu::confirm_empty_items(&self.bin_holds()),
            Page::Faces | Page::FocusOn | Page::Desktop => self.widget_page(page),
        }
    }
    /// The height of the tallest page of a menu. Its window is made for that
    /// page once, and a shorter one sits on the same lower edge.
    fn tallest(&self, m: &Menu) -> f32 {
        m.rows
            .iter()
            .filter_map(|r| match r.action {
                Action::Sub(page) => Some(m.height_of(&self.page_rows(page))),
                _ => None,
            })
            .fold(m.height(), f32::max)
    }
    /// Build the menu and draw its first frame, without showing the window.
    /// `x` is where on the Dock it hangs, and `slot` where a new item goes.
    fn open_menu(&mut self, rows: Vec<Item>, tile: usize, count: usize, x: f32, slot: usize) {
        self.popup_owner = Owner::Dock;
        let mut m = Menu::new(rows, Some(tile), count);
        m.slot = slot;
        m.room = self.tallest(&m);
        m.x = PAD;
        m.y = PAD + m.room - m.height();
        let s = self.dock_at;
        self.place_popup_at(s, x, m.room);
        // It grows out of the tile below it.
        m.from = self.screens[s].dock.as_ref().map(|(dock, _)| {
            let at = dock.bounds.left as f32 + x * dock.scale;
            let (left, scale) = (self.menu.bounds.left as f32, self.menu.scale);
            ((at - left) / scale, PAD + m.room)
        });
        self.popup_on = s;
        self.exiting_popup = None;
        self.card = None;
        self.exiting_card = None;
        self.items.over = None;
        self.popup = Some(m);
        let dock = self.screens[s].dock_mut();
        dock.hover = None;
        self.screens[s].dock_surface_mut().dirty = true
    }
    pub fn prepare_popup(&mut self, i: usize) -> Result<()> {
        self.dismiss_popup();
        let Some((rows, count)) = self.tile_rows(i) else {
            return Ok(());
        };
        let x = self.dock().center(i);
        let slot = i.saturating_sub(self.dock().suite_count())
            + usize::from(i >= self.dock().suite_count());
        self.open_menu(rows, i, count, x, slot);
        self.paint_popup(1. / 165.)
    }
    /// The menu of the Dock itself, opened at `x` on it: its margins, its
    /// clock, the space around its tiles.
    pub fn prepare_surface_popup(&mut self, x: f32) -> Result<()> {
        self.dismiss_popup();
        let rows = match self.dock().utility_at(x) {
            Some(kind) => menu::instrument_items(&self.bar.prefs, kind),
            None => menu::surface_items(&self.bar.prefs),
        };
        let slot = self.dock().insertion(x);
        self.open_menu(rows, CHROME, 0, x, slot);
        self.paint_popup(1. / 165.)
    }
    /// Build a menu that hangs from a point of the screen, and draw its
    /// first frame without showing the window: a Shelf item's menu, or a
    /// pinned capture's.
    pub fn prepare_menu_at(&mut self, rows: Vec<Item>, owner: Owner, x: i32, y: i32) -> Result<()> {
        self.dismiss_popup();
        self.popup_owner = owner;
        let mut m = Menu::new(rows, Some(CHROME), 0);
        m.room = self.tallest(&m);
        m.x = PAD;
        m.y = PAD + m.room - m.height();
        // The display the point is on, else the one in use.
        let s = self
            .screens
            .iter()
            .position(|s| {
                s.connected
                    && (s.rect.left..s.rect.right).contains(&x)
                    && (s.rect.top..s.rect.bottom).contains(&y)
            })
            .unwrap_or(self.active);
        let (work, from) = (self.screens[s].work, self.screens[s].scale);
        let scale = from
            .min((work.right - work.left) as f32 / (WIDTH + 2. * PAD))
            .min((work.bottom - work.top) as f32 / (m.room + 2. * PAD));
        let w = ((WIDTH + 2. * PAD) * scale).round() as i32;
        let h = ((m.room + 2. * PAD) * scale).round() as i32;
        // The card's corner sits at the point, moved in where the display ends.
        let pad = (PAD * scale).round() as i32;
        let over = (m.y * scale).round() as i32;
        let left = (x - pad).clamp(work.left, (work.right - w).max(work.left));
        let top = (y - over).clamp(work.top, (work.bottom - h).max(work.top));
        self.menu.scale = scale;
        self.menu.bounds = RECT {
            left,
            top,
            right: left + w,
            bottom: top + h,
        };
        m.from = Some(((x - left) as f32 / scale, (y - top) as f32 / scale));
        self.exiting_popup = None;
        self.card = None;
        self.exiting_card = None;
        self.items.over = None;
        self.popup = Some(m);
        self.paint_popup(1. / 165.)
    }
    pub fn show_menu_at(&mut self, rows: Vec<Item>, owner: Owner, x: i32, y: i32) -> Result<()> {
        self.prepare_menu_at(rows, owner, x, y)?;
        self.focus_popup();
        Ok(())
    }
    fn focus_popup(&mut self) {
        if self.popup.is_none() {
            return;
        }
        let hwnd = self.menu.hwnd();
        self.menu.shown = true;
        // A test shows its menu too, but not over what the user is doing.
        let how = if self.items.live {
            SW_SHOW
        } else {
            SW_SHOWNOACTIVATE
        };
        let _ = unsafe { ShowWindow(hwnd, how) };
        self.take_front(hwnd)
    }
    pub fn show_popup(&mut self, i: usize) -> Result<()> {
        self.prepare_popup(i)?;
        self.focus_popup();
        Ok(())
    }
    pub fn show_surface_popup(&mut self, x: f32) -> Result<()> {
        self.prepare_surface_popup(x)?;
        self.focus_popup();
        Ok(())
    }
    /// The outline of what the menu's window shows this frame, and how far
    /// it has faded in.
    pub fn popup_outline(&self) -> Option<(Outline, f32)> {
        if let Some(m) = self.popup.as_ref().or(self.exiting_popup.as_ref()) {
            Some((m.outline(), m.reveal.x))
        } else {
            self.card
                .as_ref()
                .or(self.exiting_card.as_ref())
                .map(|c| (c.outline(), c.reveal.x))
        }
    }
    pub fn paint_popup(&mut self, dt: f32) -> Result<()> {
        self.menu.dirty = false;
        let dt = dt * self.bar.prefs.animation_speed.factor();
        let instant = self.reduce || !self.bar.prefs.fades;
        let motion = Motion::of(&self.bar.prefs, instant);
        // A menu comes before a card, and what is arriving before what is
        // leaving. One window shows one of them.
        let moving = if let Some(m) = &mut self.popup {
            m.update(dt, instant) | keys::step(dt, instant)
        } else if let Some(m) = &mut self.exiting_popup {
            let moving = m.leave(dt, instant) | keys::step(dt, instant);
            if !moving {
                self.exiting_popup = None
            }
            moving
        } else if let Some(c) = &mut self.card {
            c.update(true, dt, motion)
        } else if let Some(c) = &mut self.exiting_card {
            let moving = c.update(false, dt, motion) && c.reveal.x > 0.;
            if !moving {
                self.exiting_card = None
            }
            moving
        } else {
            self.menu.motion = false;
            return Ok(());
        };
        self.menu.motion = moving;
        // A frame drawn for something else takes a due step with it.
        self.step_scene();
        let (b, scale, hwnd) = (self.menu.bounds, self.menu.scale, self.menu.hwnd());
        let hue = self.popup_hue();
        let region = if let Some(m) = self.popup.as_ref().or(self.exiting_popup.as_ref()) {
            self.renderer
                .frame(&mut self.menu.cache, b, scale, |c| m.draw_accent(c, hue))?;
            native::Region::Menu {
                top: m.y,
                height: m.height(),
                live: self.popup.is_some(),
            }
        } else if let Some(card) = self.card.as_ref().or(self.exiting_card.as_ref()) {
            match card.scene_box().filter(|_| !moving) {
                // At rest only the scene moves. What is around it is kept,
                // so a step of the scene draws the well alone.
                Some(patch) => self.renderer.frame_with_overlay(
                    &mut self.menu.cache,
                    b,
                    scale,
                    patch,
                    |c| card.draw_base(c, hue),
                    |c| card.draw_scene(c, hue),
                )?,
                None => self
                    .renderer
                    .frame(&mut self.menu.cache, b, scale, |c| card.draw(c, hue))?,
            }
            native::Region::Card {
                top: card.y,
                height: card.height(),
                live: self.card.is_some() && card.reachable(),
            }
        } else {
            // The last of them has faded out.
            self.menu.hide();
            self.sync_glass(MENU);
            return Ok(());
        };
        native::update_hit(hwnd, b, scale, region);
        self.menu.cache.as_ref().unwrap().submit(hwnd, b, 255)?;
        self.sync_glass(MENU);
        Ok(())
    }
    /// The accent of menus and cards. A contrast theme has its own.
    fn popup_hue(&self) -> u32 {
        if let Some(theme) = self.theme {
            theme.highlight
        } else if self.palettes[MENU].light {
            self.bar.prefs.accent_on(SurfaceId::Popups)
        } else {
            self.bar.prefs.accent.ramp().live
        }
    }
    /// Draw the next step of the scene on the card, if one is due, over the
    /// card as it was last drawn.
    pub fn paint_scene(&mut self) -> Result<()> {
        if !self.step_scene() {
            return Ok(());
        }
        let hue = self.popup_hue();
        let Some(card) = self.card.as_ref().filter(|c| c.scene_box().is_some()) else {
            // Its lights are all over it: the card is drawn whole.
            return self.paint_popup(0.);
        };
        let (b, scale) = (self.menu.bounds, self.menu.scale);
        let drawn = self
            .renderer
            .patch_overlay(&mut self.menu.cache, b, scale, |c| card.draw_scene(c, hue))?;
        match (drawn, &self.menu.cache) {
            (Some(patch), Some(cache)) => cache.submit_dirty(self.menu.hwnd(), b, 255, Some(patch)),
            // Nothing is kept to draw over: the card is drawn whole again.
            _ => self.paint_popup(0.),
        }
    }
    pub fn popup_key(&mut self, key: VIRTUAL_KEY) -> Result<()> {
        self.menu.dirty = true;
        let Some(m) = &mut self.popup else {
            return Ok(());
        };
        match key {
            VK_ESCAPE => self.dismiss_popup(),
            VK_UP => m.navigate(-1),
            VK_DOWN | VK_TAB => m.navigate(1),
            VK_HOME => (m.selected, m.hover) = (0, None),
            VK_END => (m.selected, m.hover) = (m.rows.len().saturating_sub(1), None),
            VK_LEFT | VK_BACK => {
                m.back();
            }
            VK_RIGHT if matches!(m.rows[m.selected].action, Action::Sub(_)) => {
                return self.popup_action()
            }
            VK_RETURN | VK_SPACE => return self.popup_action(),
            _ => {}
        }
        Ok(())
    }
    pub fn popup_action(&mut self) -> Result<()> {
        let Some(m) = self.popup.as_mut() else {
            return Ok(());
        };
        let Some(i) = m.dock else { return Ok(()) };
        // What cannot be undone asks to be pressed twice.
        if m.arm(m.selected, now()) {
            self.menu.dirty = true;
            return Ok(());
        }
        let (action, slot) = (m.rows[m.selected].action, m.slot);
        // A page takes the place of the one showing. The menu stays open.
        match action {
            Action::Sub(page) => {
                if page == Page::ConfirmEmpty {
                    self.bin_opens()
                }
                let rows = self.page_rows(page);
                if let Some(m) = self.popup.as_mut() {
                    m.page(rows)
                }
                self.menu.dirty = true;
                return Ok(());
            }
            Action::Back => {
                m.back();
                self.menu.dirty = true;
                return Ok(());
            }
            _ => {}
        }
        // A Shelf item's menu, or a pin's, is carried out on that.
        let owner = self.popup_owner;
        if owner != Owner::Dock {
            self.dismiss_popup();
            return match owner {
                Owner::Shelf(id) => self.shelf_action(id, action),
                Owner::Pin(pin) => self.pin_action(pin, action),
                Owner::Widget(id) => match action {
                    Action::Widget(ask) => self.widget_menu(id, ask),
                    _ => Ok(()),
                },
                Owner::Shortcut(slot) => match action {
                    Action::Settings => self.show_settings_tab(Some(2)),
                    Action::SetShortcut(action) => {
                        // A tool already in the Hub swaps places with this one.
                        let mut items = self.bar.prefs.hub_items.clone();
                        let tool = HubItem::Action(action);
                        if slot < items.len() {
                            match items.iter().position(|i| *i == tool) {
                                Some(from) => items.swap(from, slot),
                                None => items[slot] = tool,
                            }
                        }
                        self.patch_settings(serde_json::json!({"hub_items":items}))
                    }
                    Action::Remove => {
                        let mut items = self.bar.prefs.hub_items.clone();
                        if slot < items.len() && items.len() > 1 {
                            items.remove(slot);
                        }
                        self.patch_settings(serde_json::json!({"hub_items":items}))
                    }
                    _ => Ok(()),
                },
                Owner::Strip => match action {
                    Action::Settings => self.show_settings_tab(Some(6)),
                    Action::Strip(id, show) => {
                        let mut placements = self.bar.prefs.controls.clone();
                        change_strip(&mut placements, id, show, self.bar.controls().len() >= 3);
                        self.patch_settings(serde_json::json!({"controls": placements}))
                    }
                    _ => Ok(()),
                },
                Owner::Dock => Ok(()),
            };
        }
        // What follows speaks of the Dock the menu was opened from.
        if self
            .screens
            .get(self.popup_on)
            .is_some_and(|s| s.dock.is_some())
        {
            self.dock_at = self.popup_on
        }
        let tile = self
            .dock()
            .apps
            .get(i.wrapping_sub(self.dock().suite_count()))
            .map(|t| (t.id.clone(), t.kind));
        self.dismiss_popup();
        match action {
            Action::Suite(n) => self.suite(n),
            Action::Widget(ask) => self.widget_menu(0, ask),
            Action::Preferences => self.show_settings(),
            Action::AddApp => self.add_app(slot),
            Action::AddItem(id) => {
                self.toggle_item(id, slot);
                Ok(())
            }
            Action::AddSpacer | Action::AddDivider => {
                let style = if action == Action::AddDivider {
                    SpacerStyle::Divider
                } else {
                    SpacerStyle::Gap
                };
                self.add_spacer(style, slot);
                Ok(())
            }
            Action::SyncTaskbar => {
                self.sync_taskbar();
                Ok(())
            }
            Action::RefreshWeather => {
                self.refresh_weather(true);
                Ok(())
            }
            Action::SetDockWeather(show) => {
                self.patch_settings(serde_json::json!({"show_weather": show}))
            }
            Action::HideInstrument(kind) => {
                let mut kept = self.bar.prefs.dock_widgets.clone();
                kept.retain(|k| *k != kind);
                self.patch_settings(serde_json::json!({"dock_widgets": kept}))
            }
            Action::ToggleClock
            | Action::ToggleTemp
            | Action::ToggleFormat
            | Action::MoveClock
            | Action::WidgetLayout(_) => {
                let p = &mut self.bar.prefs;
                match action {
                    Action::WidgetLayout(layout) => p.dock_widget_style = layout,
                    Action::ToggleTemp => {
                        p.temperature_unit = if p.temperature_unit == TemperatureUnit::Fahrenheit {
                            TemperatureUnit::Celsius
                        } else {
                            TemperatureUnit::Fahrenheit
                        }
                    }
                    Action::ToggleFormat => {
                        p.clock_format = if p.clock_format == ClockFormat::Hour12 {
                            ClockFormat::Hour24
                        } else {
                            ClockFormat::Hour12
                        }
                    }
                    Action::MoveClock => {
                        p.clock_position = if p.clock_position == ClockPosition::Right {
                            ClockPosition::Left
                        } else {
                            ClockPosition::Right
                        }
                    }
                    _ => p.show_clock = !p.show_clock,
                }
                self.bar.persist();
                self.apply_preferences();
                self.mark_docks();
                self.ui.dirty = true;
                Ok(())
            }
            Action::DockSettings => self.show_settings_tab(Some(webview_settings::DOCK_PAGE)),
            Action::ConfirmEmpty => {
                self.empty_bin();
                Ok(())
            }
            Action::Remove => {
                if let Some((id, _)) = tile {
                    if self.bar.pins.remove(&id) {
                        self.pin_changed()
                    }
                }
                Ok(())
            }
            Action::Mute => {
                self.toggle_mute();
                Ok(())
            }
            Action::AudioSettings => {
                if self.bar.writable {
                    native::launch("ms-settings:sound", "");
                }
                Ok(())
            }
            Action::Media(n) => {
                self.media(n);
                Ok(())
            }
            Action::OpenHub => {
                self.open_hub();
                Ok(())
            }
            Action::Capture(mode) => self.capture(mode),
            Action::Record(mode) => {
                if mode == 0 {
                    self.capture(3)
                } else {
                    self.record_screen()
                }
            }
            Action::VoiceAsk => {
                self.aim_notch();
                // Whether this question goes to the web is decided once it is
                // heard, by the web access setting.
                self.toggle_voice_click(voice::pipeline::Mode::Ask { web_search: false });
                Ok(())
            }
            Action::VoiceWebSearch => {
                self.aim_notch();
                self.toggle_voice_click(voice::pipeline::Mode::Ask { web_search: true });
                Ok(())
            }
            Action::VoiceSettings => self.show_settings_tab(Some(webview_settings::VOICE_PAGE)),
            Action::OpenShelf => {
                self.open_shelf();
                Ok(())
            }
            Action::Primary
                if tile
                    .as_ref()
                    .is_some_and(|t| matches!(t.1, ItemKind::Shortcut | ItemKind::Widget)) =>
            {
                self.item_click(&tile.unwrap().0)
            }
            _ => self.dock_app(i, action),
        }
    }
}
