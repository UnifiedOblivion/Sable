//! One Alt gesture owns one snapshot. Quick taps never allocate a window or
//! register a thumbnail. While the panel is still, DWM supplies the pictures.
use super::*;
use chord::SwitchEvent;
use platform_win::preferences::{Preferences, SwitcherScope};
use std::{borrow::Cow, collections::HashMap, sync::Arc};
use window_preview::Rect;
use windows::Win32::Graphics::Dwm::*;

mod face;

struct Entry {
    raw: usize,
    pid: u32,
    title: String,
    app: String,
    icon: Option<Arc<Image>>,
    minimized: bool,
}
impl Entry {
    // The panel, UI Automation and spoken selection share the same names.
    fn names(&self, n: usize) -> (Cow<'_, str>, Option<Cow<'_, str>>) {
        let Self { title, app, .. } = self;
        let number = format!("Window {n}");
        let known = !app.is_empty() && app != "Window" && *app != number;
        match (title.is_empty(), known) {
            (true, true) => (app.into(), Some(number.into())),
            (true, false) => (number.into(), None),
            (false, _) => (title.into(), (known && app != title).then(|| app.into())),
        }
    }
    fn label(&self, n: usize) -> String {
        let (main, detail) = self.names(n + 1);
        match detail {
            Some(detail) => format!("{main}, {detail}"),
            None => main.into_owned(),
        }
    }
}

fn masked(p: &Preferences) -> bool {
    p.preview_private || p.switcher_private
}

type WindowApps<'a> = HashMap<(usize, u32), &'a discovery::Application>;

fn entries(bar: &Launcher, origin: usize, reverse: bool) -> Option<(Vec<Entry>, usize)> {
    let p = &bar.prefs;
    let list = discovery::switch_windows(
        origin,
        p.switcher_scope == SwitcherScope::Display,
        p.switcher_minimized,
        masked(p),
    );
    // Discovery already matched open windows to applications. Don't extract
    // icons from executables, launch workers or ask other apps on a keypress.
    let apps: WindowApps<'_> = bar
        .inventory
        .apps
        .iter()
        .flat_map(|app| app.windows.iter().map(move |&key| (key, app)))
        .collect();
    let mut items = list
        .into_iter()
        .map(|w| {
            let app = apps.get(&(w.raw, w.pid));
            let icon = app.and_then(|a| bar.icons.as_ref()?.images.get(&a.id).cloned());
            Entry {
                raw: w.raw,
                pid: w.pid,
                title: w.title,
                minimized: w.minimized,
                icon,
                app: app
                    .map(|a| a.name.clone())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "Window".into()),
            }
        })
        .collect();
    let selected = start(
        &mut items,
        origin,
        reverse,
        p.switcher_grouped.then_some(&apps),
    )?;
    Some((items, selected))
}

// Floating always-on-top windows can precede the foreground in Z order.
// Put the starting window first without disturbing the order of the others.
fn start(
    items: &mut Vec<Entry>,
    origin: usize,
    reverse: bool,
    group_by: Option<&WindowApps<'_>>,
) -> Option<usize> {
    let count = items.len();
    let last = count.checked_sub(1)?;
    let active = items.iter().position(|e| e.raw == origin);
    if let Some(i) = active {
        items[..=i].rotate_right(1);
    }
    let mut selected = if reverse {
        last
    } else {
        usize::from(active.is_some()).min(last)
    };
    if let Some(apps) = group_by {
        // Borrow inventory IDs only while building the snapshot. Both the
        // groups and their members follow first appearance. An unknown window
        // always gets a place of its own, even if another has the same PID.
        let mut positions = HashMap::new();
        let mut groups: Vec<Vec<Entry>> = Vec::new();
        for item in items.drain(..) {
            let id = apps
                .get(&(item.raw, item.pid))
                .map(|app| app.id.as_str())
                .filter(|id| !id.is_empty());
            let next = groups.len();
            let index = id.map_or(next, |id| *positions.entry(id).or_insert(next));
            if index == next {
                groups.push(vec![item]);
            } else {
                groups[index].push(item);
            }
        }
        // Only the opening Tab jumps to another app's most recent window.
        // A single app keeps ordinary window switching in either direction.
        if let [first, .., previous] = groups.as_slice() {
            if reverse {
                selected = count - previous.len();
            } else if active.is_some() {
                selected = first.len();
            }
        }
        items.extend(groups.into_iter().flatten());
    }
    Some(selected)
}

fn step(at: usize, count: usize, columns: usize, page: usize, key: SwitchEvent) -> usize {
    use SwitchEvent::*;
    match key {
        Next | Right => (at + 1) % count,
        Previous | Left => (at + count - 1) % count,
        Home => 0,
        End => count - 1,
        PageUp => at.saturating_sub(page),
        PageDown => (at + page).min(count - 1),
        Up | Down if columns >= count => {
            step(at, count, 1, page, if key == Up { Left } else { Right })
        }
        Up if at >= columns => at - columns,
        Up => at + (count - 1 - at) / columns * columns,
        Down if at + columns < count => at + columns,
        Down => at % columns,
        _ => at,
    }
}

// The hook supplies ASCII. Compare in place, including when a later occurrence
// starts a word and the first one was inside another word.
fn find_rank(name: &str, query: &str) -> Option<u8> {
    if query.is_empty() {
        return Some(0);
    }
    let mut rank = None;
    for (i, part) in name.as_bytes().windows(query.len()).enumerate() {
        if part.eq_ignore_ascii_case(query.as_bytes()) {
            if i == 0 {
                return Some(0);
            }
            if !name[..i].ends_with(char::is_alphanumeric) {
                return Some(1);
            }
            rank = Some(2);
        }
    }
    rank
}

// Only this gesture owns the query. Sort indices, never the visible snapshot.
#[derive(Default)]
struct Finder {
    query: String,
    matches: Vec<(u8, usize)>,
    changed: bool,
}

impl Finder {
    fn refresh(&mut self, entries: &[Entry], private: bool, selected: usize) -> usize {
        self.changed = true;
        self.matches.clear();
        for (i, entry) in entries.iter().enumerate() {
            let app = find_rank(&entry.app, &self.query);
            let rank = if private || app == Some(0) {
                app
            } else {
                app.into_iter()
                    .chain(find_rank(&entry.title, &self.query))
                    .min()
            };
            if let Some(rank) = rank {
                self.matches.push((rank, i));
            }
        }
        if self.query.is_empty() {
            return selected;
        }
        self.matches.sort_unstable();
        self.matches.first().map_or(selected, |&(_, i)| i)
    }

    fn move_to(&self, selected: usize, page: usize, key: SwitchEvent) -> usize {
        let Some(at) = self.matches.iter().position(|&(_, i)| i == selected) else {
            return selected;
        };
        // Search results are a ranked list. The full grid stays in place.
        let next = step(at, self.matches.len(), 1, page, key);
        self.matches[next].1
    }
}

fn fit(area: Rect, size: (i32, i32), scale: f32) -> RECT {
    let (w, h) = (size.0.max(1) as f32, size.1.max(1) as f32);
    let factor = (area.w / w).min(area.h / h);
    let (dx, dy) = ((area.w - w * factor) / 2., (area.h - h * factor) / 2.);
    let px = |v: f32| (v * scale).round() as i32;
    RECT {
        left: px(area.x + dx),
        right: px(area.x + area.w - dx),
        top: px(area.y + dy),
        bottom: px(area.y + area.h - dy),
    }
}

struct Picture {
    handle: isize,
    bounds: RECT,
}
impl Drop for Picture {
    fn drop(&mut self) {
        unsafe {
            let _ = DwmUnregisterThumbnail(self.handle);
        }
    }
}
impl Picture {
    fn attach(dest: HWND, area: Rect, entry: &Entry, scale: f32, alpha: u8) -> Option<Self> {
        if entry.minimized || !discovery::window_ok(entry.raw, entry.pid) {
            return None;
        }
        let (handle, size) = window_preview::thumbnail(dest, entry.raw)?;
        let pic = Self {
            handle,
            bounds: fit(area, size, scale),
        };
        (size.0 > 0 && size.1 > 0 && pic.show(alpha)).then_some(pic)
    }

    fn show(&self, alpha: u8) -> bool {
        let props = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_OPACITY | DWM_TNP_VISIBLE,
            rcDestination: self.bounds,
            opacity: alpha,
            fVisible: true.into(),
            ..Default::default()
        };
        unsafe { DwmUpdateThumbnailProperties(self.handle, &props).is_ok() }
    }
}

struct Panel {
    // Unregister the pictures before their destination dies.
    pictures: Vec<Option<Picture>>,
    cache: Option<Cache>,
    win: Window,
    first: usize,
    drawn: Option<usize>,
    match_count: Option<usize>,
    born: f64,
    alpha: u8,
}

struct Session {
    origin: usize,
    entries: Vec<Entry>,
    selected: usize,
    find: Option<Finder>,
    layout: face::Layout,
    bounds: RECT,
    scale: f32,
    private: bool,
    reveal: f64,
    panel: Option<Panel>,
    pointer: Option<(i32, i32)>,
    check: f64,
    missed_release: bool,
}

impl Session {
    fn navigate(&mut self, key: SwitchEvent) {
        use SwitchEvent::*;
        match (&mut self.find, key) {
            (None, Find) => self.find = Some(Finder::default()),
            (Some(f), Character(c)) => f.query.push(c.to_ascii_lowercase()),
            (Some(f), Backspace) => {
                if f.query.pop().is_none() {
                    return;
                }
            }
            (Some(f), _) if !f.query.is_empty() => {
                self.selected = f.move_to(self.selected, self.layout.slots.len(), key);
                return;
            }
            _ => {
                self.selected = step(
                    self.selected,
                    self.entries.len(),
                    self.layout.columns,
                    self.layout.slots.len(),
                    key,
                );
                return;
            }
        }
        if let Some(f) = &mut self.find {
            self.selected = f.refresh(&self.entries, self.private, self.selected);
        }
    }

    fn target(&self) -> Option<&Entry> {
        if self.find.as_ref().is_some_and(|f| f.matches.is_empty()) {
            return None;
        }
        self.entries.get(self.selected)
    }

    fn choose(&mut self, i: usize, press: bool) -> bool {
        if i >= self.entries.len() {
            return false;
        }
        if press {
            // A click or an explicit accessibility invocation can still
            // choose any visible window, even when nothing matches.
            self.find = None;
        } else if self
            .find
            .as_ref()
            .is_some_and(|f| !f.query.is_empty() && !f.matches.iter().any(|&(_, j)| j == i))
        {
            // Passing over a nonmatch must not change what Alt-up accepts.
            return false;
        }
        self.selected = i;
        true
    }

    fn match_count(&self) -> Option<usize> {
        self.find
            .as_ref()
            .filter(|f| !f.query.is_empty())
            .map(|f| f.matches.len())
    }

    fn announcement(&self) -> String {
        let Some(entry) = self.target() else {
            return "No matches. Release Alt to cancel".into();
        };
        let mut label = format!(
            "{}, {} of {}",
            entry.label(self.selected),
            self.selected + 1,
            self.entries.len()
        );
        if entry.minimized {
            label.push_str(", Minimized");
        }
        match self.match_count() {
            Some(1) => label.push_str(", 1 match"),
            Some(n) => label.push_str(&format!(", {n} matches")),
            None => {}
        }
        label
    }

    fn first(&self) -> usize {
        let count = self.layout.slots.len();
        self.selected / count * count
    }

    fn hit(&self, x: i32, y: i32) -> Option<usize> {
        let i = self.layout.slots.iter().position(|slot| {
            slot.hit
                .contains(x as f32 / self.scale, y as f32 / self.scale)
        })?;
        let at = self.panel.as_ref()?.first + i;
        (at < self.entries.len()).then_some(at)
    }

    fn paint(&mut self, renderer: &Renderer, skin: Palette, t: f64, instant: bool) -> Result<bool> {
        if t < self.reveal {
            return Ok(false);
        }
        let first = self.first();
        if self.panel.is_none() {
            self.panel = Some(Panel {
                pictures: Vec::new(),
                cache: None,
                win: window_preview::window()?,
                first: usize::MAX,
                drawn: None,
                match_count: None,
                born: t,
                alpha: 0,
            });
        }
        // A miss keeps the last position but presents no selection, including
        // to UI Automation. Only speak a changed selection or match count.
        let chosen = self.target().map(|_| self.selected);
        let match_count = self.match_count();
        let panel = self.panel.as_mut().unwrap();
        let selection_changed = panel.drawn != chosen;
        let announce = selection_changed || panel.match_count != match_count;
        let redraw = first != panel.first
            || selection_changed
            || self.find.as_ref().is_some_and(|f| f.changed);
        if !redraw && panel.alpha == 255 {
            return Ok(false);
        }
        let alpha = if instant {
            255
        } else {
            let left = (1. - (t - panel.born) / 0.11).clamp(0., 1.);
            (255. - 195. * left.powi(3)).round() as u8
        };
        let hwnd = panel.win.0;
        if first != panel.first {
            panel.pictures.clear();
            panel.first = first;
            for (entry, slot) in self.entries[first..].iter().zip(&self.layout.slots) {
                let picture = if self.private {
                    None
                } else {
                    slot.picture
                        .and_then(|area| Picture::attach(hwnd, area, entry, self.scale, alpha))
                };
                panel.pictures.push(picture);
            }
        } else if alpha != panel.alpha {
            for p in panel.pictures.iter().flatten() {
                p.show(alpha);
            }
        }
        if redraw {
            let live: Vec<_> = panel.pictures.iter().map(Option::is_some).collect();
            renderer.frame(&mut panel.cache, self.bounds, self.scale, |c| {
                face::draw(
                    c,
                    window_preview::thick(skin),
                    &self.layout,
                    &self.entries,
                    self.selected,
                    first,
                    &live,
                    self.find
                        .as_ref()
                        .map(|f| (f.query.as_str(), f.matches.len())),
                )
            })?;
            if let Some(f) = &mut self.find {
                f.changed = false;
            }
        }
        panel
            .cache
            .as_ref()
            .unwrap()
            .submit(hwnd, self.bounds, alpha)?;
        if panel.alpha == 0 {
            unsafe {
                SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )?;
            }
        }
        panel.alpha = alpha;
        panel.drawn = chosen;
        panel.match_count = match_count;
        Ok(announce)
    }
}

#[derive(Default)]
pub struct Switcher(Option<Session>);

pub(super) struct Row {
    pub position: usize,
    pub total: usize,
    pub label: String,
    pub minimized: bool,
    pub selected: bool,
    pub hit: Rect,
}
impl Switcher {
    pub fn active(&self) -> bool {
        self.0.is_some()
    }
    pub fn owns(&self, hwnd: HWND) -> bool {
        self.0
            .as_ref()
            .and_then(|s| s.panel.as_ref())
            .is_some_and(|p| p.win.0 == hwnd)
    }
    pub fn wait(&self, t: f64, timeout: f64) -> f64 {
        let Some(session) = &self.0 else {
            return timeout;
        };
        let wait = timeout.min((session.check - t).max(0.));
        match &session.panel {
            None => wait.min((session.reveal - t).max(0.)),
            Some(panel) if panel.alpha != 255 => wait.min(1. / 60.),
            Some(_) => wait,
        }
    }
    // Materialize only when an accessibility client actually asks.
    pub(super) fn rows(&self, hwnd: HWND) -> Option<(RECT, f32, Vec<Row>)> {
        let s = self.0.as_ref()?;
        let p = s.panel.as_ref().filter(|p| p.win.0 == hwnd)?;
        let rows = s.entries[p.first..]
            .iter()
            .zip(&s.layout.slots)
            .enumerate()
            .map(|(i, (e, slot))| {
                let position = p.first + i;
                Row {
                    position,
                    total: s.entries.len(),
                    hit: slot.hit,
                    label: e.label(position),
                    minimized: e.minimized,
                    selected: p.drawn == Some(position),
                }
            })
            .collect();
        Some((s.bounds, s.scale, rows))
    }
}

impl App {
    pub(super) fn cancel_switch(&mut self) {
        if self.switcher.0.take().is_some() {
            chord::cancel_switcher();
        }
    }

    fn begin_switch(&mut self, reverse: bool) -> Option<Session> {
        let t = now();
        let origin = unsafe { GetForegroundWindow() }.0 as usize;
        let (items, selected) = entries(&self.bar, origin, reverse)?;
        let monitor = Monitor::current(false)
            .ok()
            .or_else(|| self.screens.get(self.active).map(Screen::monitor))?;
        let scale = monitor.scale;
        let work = monitor.work;
        let room = (
            (work.right - work.left) as f32 / scale,
            (work.bottom - work.top) as f32 / scale,
        );
        let p = &self.bar.prefs;
        let layout = face::layout(items.len(), room, p);
        let bounds = monitor.rect(layout.w, layout.h, 0.5);
        let mut pt = POINT::default();
        let pointer = unsafe { GetCursorPos(&mut pt) }
            .ok()
            .map(|_| (pt.x - bounds.left, pt.y - bounds.top));
        Some(Session {
            origin,
            entries: items,
            selected,
            find: None,
            layout,
            bounds,
            scale,
            private: masked(p),
            reveal: t + f64::from(p.switcher_delay_ms) / 1000.,
            panel: None,
            pointer,
            check: t + 0.12,
            missed_release: false,
        })
    }

    fn accept_switch(&mut self) {
        let Some(session) = self.switcher.0.take() else {
            return;
        };
        let Some(e) = session.target() else {
            return;
        };
        let (raw, pid) = (e.raw, e.pid);
        let front = unsafe { GetForegroundWindow() }.0 as usize;
        if raw == session.origin || (front != 0 && front != session.origin) {
            return;
        }
        // Close and release every DWM registration before changing focus.
        drop(session);
        if !discovery::focus_window(raw, pid) && discovery::window_ok(raw, pid) {
            // Windows has the last word on foreground activation.
            unsafe {
                let _ = FlashWindowEx(&FLASHWINFO {
                    cbSize: size_of::<FLASHWINFO>() as u32,
                    hwnd: HWND(raw as _),
                    dwFlags: FLASHW_TRAY,
                    uCount: 3,
                    dwTimeout: 0,
                });
            }
        }
    }

    pub(super) fn switch_event(&mut self, key: SwitchEvent) {
        if !self.bar.writable
            || !self.bar.prefs.switcher_enabled
            || self.switcher_failed
            || self.capturing_hotkey.is_some()
        {
            self.cancel_switch();
            return;
        }
        match key {
            // The hook already ended this gesture. Do not reset a second
            // fast Alt+Tab whose messages may be waiting just behind it.
            SwitchEvent::Cancel => self.switcher.0 = None,
            SwitchEvent::Accept => self.accept_switch(),
            _ => {
                if let Some(s) = &mut self.switcher.0 {
                    s.navigate(key);
                } else if matches!(key, SwitchEvent::Next | SwitchEvent::Previous) {
                    self.close_preview(true);
                    self.switcher.0 = self.begin_switch(key == SwitchEvent::Previous);
                    if self.switcher.0.is_none() {
                        // A display can disappear or have no eligible windows.
                        // Leave arrows and Enter with the foreground app.
                        chord::cancel_switcher();
                    }
                }
            }
        }
    }

    pub(super) fn switch_choose(&mut self, i: usize, press: bool) {
        if let Some(s) = &mut self.switcher.0 {
            if s.choose(i, press) && press {
                chord::cancel_switcher();
                self.accept_switch();
            }
        }
    }

    pub(super) fn switch_mouse(&mut self, msg: &MSG) {
        let Some(s) = &mut self.switcher.0 else {
            return;
        };
        if msg.message == WM_MOUSEWHEEL {
            let delta = (msg.wParam.0 >> 16) as i16;
            if delta != 0 {
                self.switch_event(if delta > 0 {
                    SwitchEvent::Previous
                } else {
                    SwitchEvent::Next
                });
            }
            return;
        }
        let x = i32::from(msg.lParam.0 as i16);
        let y = i32::from((msg.lParam.0 >> 16) as i16);
        // Showing a window under a stationary pointer produces WM_MOUSEMOVE.
        // Do not let it undo the user's keyboard selection.
        let press = msg.message == WM_LBUTTONDOWN;
        if !press && (msg.message != WM_MOUSEMOVE || s.pointer.replace((x, y)) == Some((x, y))) {
            return;
        }
        if let Some(i) = s.hit(x, y) {
            self.switch_choose(i, press);
        }
    }

    pub(super) fn switch_tick(&mut self, t: f64) {
        let Some(s) = &mut self.switcher.0 else {
            return;
        };
        if t >= s.check {
            // Lost key-up (e.g. a secure desktop), display switch or other
            // foreground change: dismiss rather than make a surprise choice.
            let alt = unsafe { GetAsyncKeyState(VK_LMENU.0 as i32) } < 0;
            let front = unsafe { GetForegroundWindow() }.0 as usize;
            if front != s.origin || (!alt && s.missed_release) {
                self.cancel_switch();
                return;
            }
            s.check = t + 0.12;
            s.missed_release = !alt;
        }
        match s.paint(
            &self.renderer,
            self.palettes[MENU],
            t,
            self.reduce || !self.bar.prefs.fades,
        ) {
            Ok(true) => {
                let label = s.announcement();
                self.announce_as(&label, access::Say::Place);
            }
            Ok(false) => {}
            Err(e) => {
                eprintln!("Window switcher: {e}");
                self.cancel_switch();
                self.switcher_failed = true;
                self.sync_chord_hook();
                self.ui.dirty = true;
            }
        }
    }
}

#[cfg(test)]
mod tests;
