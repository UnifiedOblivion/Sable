//! Explorer owns notification icons. Enumerate only its notification area and
//! invoke its accessibility providers without simulating mouse clicks.
use super::*;
use std::collections::{HashMap, HashSet};
use windows::{
    core::{w, Interface, PCWSTR},
    Win32::UI::Accessibility::*,
};

mod providers;
mod registered;
use providers::{Icon, Key};

fn with_explorer<T>(read: impl FnOnce(&IUIAutomation) -> Result<T>) -> Result<T> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let result =
            CoCreateInstance::<_, IUIAutomation>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
                .and_then(|uia| {
                    let a = uia.cast::<IUIAutomation2>()?;
                    a.SetConnectionTimeout(800)?;
                    a.SetTransactionTimeout(800)?;
                    // On by default, and gives the keyboard to the
                    // taskbar for every icon that is worked.
                    a.SetAutoSetFocus(false)?;
                    read(&uia)
                });
        CoUninitialize();
        result
    }
}

pub const READY: u32 = WM_APP + 34;
// Read only the visible Explorer-owned icon cell. Never use a desktop crop:
// the UIA tree may be stale or another window may cover the taskbar.
fn explorer_icon(el: &IUIAutomationElement, hwnd: HWND) -> Option<std::sync::Arc<Image>> {
    use windows::Win32::Graphics::Gdi::*;
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || el.CurrentIsOffscreen().ok()?.as_bool() {
            return None;
        }
        let cell = el.CurrentBoundingRectangle().ok()?;
        let mut rect = RECT::default();
        GetWindowRect(hwnd, &mut rect).ok()?;
        let (w, h) = (cell.right - cell.left, cell.bottom - cell.top);
        if !(12..=128).contains(&w)
            || !(12..=128).contains(&h)
            || cell.left < rect.left
            || cell.top < rect.top
            || cell.right > rect.right
            || cell.bottom > rect.bottom
        {
            return None;
        }
        let center = POINT {
            x: cell.left + w / 2,
            y: cell.top + h / 2,
        };
        if GetAncestor(WindowFromPoint(center), GA_ROOT) != hwnd {
            return None;
        }
        let edge = w.min(h);
        let x = center.x - rect.left - edge / 2;
        let y = center.y - rect.top - edge / 2;
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: edge,
                biHeight: -edge,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let bitmap =
            Bitmap(CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?);
        let dc = MemoryDc(CreateCompatibleDC(None));
        if dc.0.is_invalid() || bits.is_null() {
            return None;
        }
        let old = SelectObject(dc.0, bitmap.0.into());
        if old.is_invalid() {
            return None;
        }
        let source = GetWindowDC(Some(hwnd));
        if source.is_invalid() {
            SelectObject(dc.0, old);
            return None;
        }
        let copied = BitBlt(dc.0, 0, 0, edge, edge, Some(source), x, y, SRCCOPY);
        ReleaseDC(Some(hwnd), source);
        SelectObject(dc.0, old);
        copied.ok()?;
        if !GdiFlush().as_bool() {
            return None;
        }
        let pixels = std::slice::from_raw_parts(bits.cast::<u8>(), (edge * edge * 4) as usize);
        icon_cell(pixels, edge as usize).map(std::sync::Arc::new)
    }
}
fn icon_cell(pixels: &[u8], edge: usize) -> Option<Image> {
    let mut extent = 0;
    let mut data = pixels.to_vec();
    for (i, p) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let diff = (0..3).map(|j| p[j].abs_diff(pixels[j])).max()?;
        if diff < 16 {
            p.fill(0);
            continue;
        }
        p[3] = 255;
        extent = extent
            .max((i % edge).abs_diff(edge / 2))
            .max((i / edge).abs_diff(edge / 2));
    }
    if extent < 3 {
        return None;
    }
    let pad = (edge / 2).saturating_sub(extent + 1);
    let side = edge - 2 * pad;
    let mut cropped = Vec::with_capacity(side * side * 4);
    for row in pad..edge - pad {
        cropped.extend_from_slice(&data[(row * edge + pad) * 4..(row * edge + pad + side) * 4]);
    }
    Some(Image {
        width: side as u32,
        height: side as u32,
        pixels: cropped,
    })
}
/// Explorer can hide its taskbar or render it through a compositor that has
/// no GDI bitmap. Its per-user icon snapshots are a second source of pixels.
/// A snapshot alone says nothing about whether the app still has an icon.
struct CachedIcon {
    subkey: String,
    tooltip: String,
    stem: String,
}
impl CachedIcon {
    fn score(&self, name: &str) -> usize {
        let label = label(name).to_lowercase();
        let prefix = |n: &str| {
            n.len() >= 3
                && label
                    .strip_prefix(n)
                    .is_some_and(|s| s.chars().next().is_none_or(|c| !c.is_alphanumeric()))
        };
        let friendly = match self.stem.as_str() {
            "radeonsoftware" => "amd software",
            "taskmgr" => "task manager",
            "securityhealthsystray" => "windows security",
            "nvcontainer" => "nvidia",
            "onedrive" => "onedrive",
            "ms-teams" => "microsoft teams",
            "shellexperiencehost" => "windows shell experience host",
            _ => "",
        };
        if self.tooltip == label {
            5000
        } else if prefix(friendly) {
            2500
        } else if prefix(&self.tooltip) {
            3000 + self.tooltip.len()
        } else if prefix(&self.stem) {
            1000 + self.stem.len()
        } else {
            0
        }
    }
}
fn tray_snapshots(rows: &mut IconList, mut hidden: Option<registered::Hidden>) {
    use windows::{
        core::{HSTRING, PWSTR},
        Win32::System::Registry::*,
    };
    if hidden.is_none() && rows.iter().all(|r| r.1.is_some()) {
        return;
    }
    unsafe {
        let mut root = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Control Panel\\NotifyIconSettings"),
            None,
            KEY_READ,
            &mut root,
        )
        .is_err()
        {
            return;
        }
        let mut index = Vec::new();
        for n in 0..1024 {
            let mut b = [0u16; 96];
            let mut count = b.len() as u32;
            if RegEnumKeyExW(
                root,
                n,
                Some(PWSTR(b.as_mut_ptr())),
                &mut count,
                None,
                None,
                None,
                None,
            )
            .is_err()
            {
                break;
            }
            let subkey = String::from_utf16_lossy(&b[..count as usize]);
            let get = |field: PCWSTR| {
                let mut buf = [0u16; 1024];
                let mut len = 2048;
                if RegGetValueW(
                    root,
                    &HSTRING::from(&subkey),
                    field,
                    RRF_RT_REG_SZ,
                    None,
                    Some(buf.as_mut_ptr().cast()),
                    Some(&mut len),
                )
                .is_err()
                {
                    return String::new();
                }
                String::from_utf16_lossy(
                    &buf[..buf.iter().position(|b| *b == 0).unwrap_or(buf.len())],
                )
            };
            let path = get(w!("ExecutablePath"));
            let stem = std::path::Path::new(&path)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_lowercase();
            let name = get(w!("InitialTooltip"));
            let tooltip = label(&name).to_lowercase();
            if let Some(hidden) = &mut hidden {
                let number = |field: PCWSTR| {
                    let mut value = 0u32;
                    let mut bytes = 4;
                    RegGetValueW(
                        root,
                        &HSTRING::from(&subkey),
                        field,
                        RRF_RT_REG_DWORD,
                        None,
                        Some((&raw mut value).cast()),
                        Some(&mut bytes),
                    )
                    .is_ok()
                    .then_some(value)
                };
                hidden.add(
                    rows,
                    registered::Candidate {
                        subkey: &subkey,
                        name: &name,
                        path: &path,
                        guid: &get(w!("IconGuid")),
                        uid: number(w!("UID")),
                        promoted: number(w!("IsPromoted")) == Some(1),
                    },
                );
            }
            index.push(CachedIcon {
                subkey,
                stem,
                tooltip,
            });
        }
        for (item, img) in rows.iter_mut().filter(|r| r.1.is_none()) {
            let Some((_, best)) = index
                .iter()
                .map(|c| {
                    (
                        if item.registration.is_some() {
                            usize::from(c.subkey == item.id)
                        } else {
                            c.score(&item.name)
                        },
                        c,
                    )
                })
                .filter(|(s, _)| *s > 0)
                .max_by_key(|(s, _)| *s)
            else {
                continue;
            };
            let mut data = vec![0u8; 65536];
            let mut size = data.len() as u32;
            if RegGetValueW(
                root,
                &HSTRING::from(&best.subkey),
                w!("IconSnapshot"),
                RRF_RT_REG_BINARY,
                None,
                Some(data.as_mut_ptr().cast()),
                Some(&mut size),
            )
            .is_err()
            {
                continue;
            }
            data.truncate(size as usize);
            if data.len() >= 24
                && data[16..24]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .all(|v| (1..=256).contains(&u32::from_be_bytes(*v)))
            {
                *img = render::decode_png(&data).map(std::sync::Arc::new);
            }
        }
        let _ = RegCloseKey(root);
    }
}
type IconList = Vec<(Key, Option<std::sync::Arc<Image>>)>;
// The page size of island::TrayPanel.
const PAGE: usize = 6;
struct Entry {
    key: Key,
    native: Option<std::sync::Arc<Image>>,
    icon_id: Option<String>,
}
#[derive(Default)]
pub struct Area {
    // Keep Explorer's order, including apps hidden in Sable. While reading a
    // new list, only the names from the last successful read are available.
    entries: Option<Vec<Entry>>,
    names: Vec<String>,
    pub(super) revision: u32,
    pub(super) unavailable: bool,
    requested: bool,
    // Each row in the Notch points to one particular Explorer key.
    visible: Vec<usize>,
    worker: Option<live::Worker<Result<Reply>>>,
}
enum Job {
    List,
    Hidden,
    Activate(Key, bool),
}
enum Reply {
    List(IconList),
    Activated,
}
fn rows(icons: Vec<Icon>) -> IconList {
    let hidden = registered::Hidden::before_opening(&icons);
    let mut rows: IconList = icons
        .into_iter()
        .filter(|icon| !icon.key.chevron)
        .map(|icon| (icon.key, explorer_icon(&icon.element, icon.hwnd)))
        .collect();
    tray_snapshots(&mut rows, hidden);
    rows
}

fn invoke(el: &IUIAutomationElement, menu: bool) -> Result<()> {
    unsafe {
        // The person has just clicked in Sable, so Sable may let the app of
        // this icon come forward. A menu that is not in front does not close
        // with a click beside it.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        if menu {
            // A stale icon or a refused menu must never redirect an Apps
            // key to whatever window happens to have the keyboard now.
            el.cast::<IUIAutomationElement3>()?.ShowContextMenu()
        } else if let Ok(pattern) =
            el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
        {
            pattern.Invoke()
        } else {
            el.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(
                UIA_LegacyIAccessiblePatternId,
            )?
            .DoDefaultAction()
        }
    }
}

fn reveal(a: &IUIAutomation, icons: Vec<Icon>) -> Result<Vec<Icon>> {
    // Only after a click on Hidden icons or on a verified hidden app.
    // Do not toggle an already open overflow shut.
    if icons
        .iter()
        .any(|i| i.key.overflow && unsafe { IsWindowVisible(i.hwnd) }.as_bool())
    {
        return Ok(icons);
    }
    invoke(providers::target(&icons, None)?, false)?;
    // Explorer builds this tree in stages. Wait for the same set on two
    // reads before fetching pictures, not just the first icon.
    let mut last = Vec::<Icon>::new();
    for _ in 0..6 {
        std::thread::sleep(Duration::from_millis(70));
        let Ok(next) = providers::scan(a) else {
            continue;
        };
        if !next.iter().any(|i| i.key.overflow) {
            continue;
        }
        let ready = providers::settled(last.iter().map(|i| &i.key), next.iter().map(|i| &i.key));
        last = next;
        if ready {
            break;
        }
    }
    if last.is_empty() {
        return Err(E_FAIL.into());
    }
    Ok(last)
}

fn run(job: Job) -> Result<Reply> {
    with_explorer(|a| {
        let icons = providers::scan(a)?;
        match job {
            Job::List => Ok(Reply::List(rows(icons))),
            Job::Hidden => Ok(Reply::List(rows(reveal(a, icons)?))),
            Job::Activate(key, menu) => {
                if !icons.iter().any(|i| i.key.explorer == key.explorer) {
                    return Err(E_FAIL.into());
                }
                if let Some(reg) = key.registration {
                    if reg.rect().is_none() {
                        return Err(E_FAIL.into());
                    }
                    let open = reveal(a, icons)?;
                    invoke(registered::target(&open, &key)?, menu)?;
                } else {
                    // Clicking the Notch can dismiss Explorer's flyout.
                    // Re-open it only on request and recheck the same ID.
                    let icons = if key.overflow && !icons.iter().any(|i| i.key.overflow) {
                        reveal(a, icons)?
                    } else {
                        icons
                    };
                    invoke(providers::target(&icons, Some(&key))?, menu)?;
                }
                Ok(Reply::Activated)
            }
        }
    })
}
/// A standard menu another app has just opened, moved to the point that was
/// clicked when it opened somewhere else. A menu an app draws itself is left
/// alone, and so is one already at the pointer.
fn bring_menu(at: POINT) {
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    unsafe {
        let own = GetCurrentProcessId();
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(20));
            let mut after = None;
            while let Ok(menu) = FindWindowExW(None, after, w!("#32768"), PCWSTR::null()) {
                after = Some(menu);
                let mut pid = 0;
                GetWindowThreadProcessId(menu, Some(&mut pid));
                let mut r = RECT::default();
                if pid == own || !IsWindowVisible(menu).as_bool() {
                    continue;
                }
                if GetWindowRect(menu, &mut r).is_err() {
                    return;
                }
                let near = |v: i32, lo: i32, hi: i32| (lo - 48..=hi + 48).contains(&v);
                if near(at.x, r.left, r.right) && near(at.y, r.top, r.bottom) {
                    return;
                }
                let mut screen = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if !GetMonitorInfoW(MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST), &mut screen)
                    .as_bool()
                {
                    return;
                }
                let (w, h) = (r.right - r.left, r.bottom - r.top);
                let area = screen.rcWork;
                let x = at.x.min(area.right - w).max(area.left);
                let y = at.y.min(area.bottom - h).max(area.top);
                let _ = SetWindowPos(
                    menu,
                    None,
                    x,
                    y,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
                return;
            }
        }
    }
}
const LINE_ENDS: [char; 5] = ['\r', '\n', '\u{85}', '\u{2028}', '\u{2029}'];

fn app_name(text: &str) -> Option<&str> {
    if text.contains(char::is_control) || text.contains(['\u{2028}', '\u{2029}']) {
        return None;
    }
    let name = text.trim();
    (!name.is_empty()).then_some(name)
}
fn label(name: &str) -> &str {
    // Splitting before trimming keeps a blank name from promoting a status
    // line to the app's name. A saved preference must itself be one line.
    name.split(LINE_ENDS)
        .next()
        .and_then(app_name)
        .unwrap_or("")
}
fn ordered(entries: &[Entry], prefs: &Preferences) -> Vec<usize> {
    if prefs.tray_favorites.is_empty() && prefs.tray_hidden.is_empty() {
        return (0..entries.len()).collect();
    }
    let mut favorites = HashMap::new();
    for (i, name) in prefs.tray_favorites.iter().enumerate() {
        if let Some(name) = app_name(name) {
            favorites.entry(name.to_lowercase()).or_insert(i);
        }
    }
    let hidden: HashSet<_> = prefs
        .tray_hidden
        .iter()
        .filter_map(|s| app_name(s))
        .map(str::to_lowercase)
        .collect();
    let mut order = Vec::with_capacity(entries.len());
    for (i, entry) in entries.iter().enumerate() {
        let name = label(&entry.key.name).to_lowercase();
        if !hidden.contains(&name) {
            let rank = favorites.get(&name).copied().unwrap_or(usize::MAX);
            order.push((rank, i));
        }
    }
    // Explorer breaks ties, including separate icons with the same name.
    order.sort_unstable();
    order.into_iter().map(|(_, i)| i).collect()
}
impl Area {
    fn activation(&self, i: usize, menu: bool) -> Option<Job> {
        let row = self.entries.as_ref()?.get(*self.visible.get(i)?)?;
        Some(Job::Activate(row.key.clone(), menu))
    }
}
fn match_icon<'a>(
    apps: &'a [discovery::Application],
    name: &str,
) -> Option<&'a discovery::Application> {
    let name = label(name).to_lowercase();
    apps.iter()
        .filter(|app| {
            let n = app.name.trim().to_lowercase();
            n.len() >= 2
                && !app.icon.is_empty()
                && name
                    .strip_prefix(&n)
                    .is_some_and(|tail| tail.chars().next().is_none_or(|ch| !ch.is_alphanumeric()))
        })
        .max_by_key(|app| app.name.len())
}
impl App {
    /// Names from the last tray read, including apps hidden in the Notch.
    pub fn tray_names(&self) -> Vec<String> {
        self.area.names.clone()
    }
    /// Settings can read the list on demand without opening the Notch or
    /// moving focus. Never interrupt an app activation already in progress.
    pub fn request_tray_names(&mut self) {
        if !self.bar.writable || self.area.worker.is_some() {
            self.tray_response(false);
            return;
        }
        self.area.requested = true;
        self.area.worker = Some(items::spawn(READY, || run(Job::List)));
    }
    fn tray_response(&mut self, success: bool) {
        self.area.revision = self.area.revision.wrapping_add(1);
        self.area.unavailable = !success;
        self.ui.dirty = true;
    }
    pub fn refresh_tray(&mut self) {
        if !self.bar.writable || self.area.worker.is_some() {
            return;
        }
        let Some(at) = self.tray_screen() else {
            return;
        };
        self.area.entries = None;
        self.area.visible.clear();
        self.screens[at].island_mut().tray = island::TrayPanel {
            status: "Reading Windows tray…",
            ..Default::default()
        };
        self.area.worker = Some(items::spawn(READY, || run(Job::List)));
    }
    pub fn tray_action(&mut self, item: Option<(usize, bool)>) {
        if !self.bar.writable
            || self.area.worker.is_some()
            || self.tray_screen() != Some(self.notch_at)
        {
            return;
        }
        let job = match item {
            Some((i, menu)) => {
                let tray = &self.island().tray;
                if tray.power || tray.page != i / PAGE {
                    return;
                }
                let Some(job) = self.area.activation(i, menu) else {
                    return;
                };
                job
            }
            None => Job::Hidden,
        };
        if matches!(job, Job::Hidden) {
            // Opening the overflow is always a user action. Keep the notch available
            // for its newly exposed entries while the native menu is present.
            self.area.worker = Some(items::spawn(READY, || run(Job::Hidden)));
        } else if matches!(job, Job::Activate(_, true)) {
            // The app's own menu opens beside the Notch, which stays as it
            // is. Most apps open it at the pointer; one that opens it at its
            // hidden taskbar icon is brought to where the click was.
            let anchor = self.menu_point();
            self.area.worker = Some(items::spawn(READY, move || {
                run(job)?;
                if let Some(at) = anchor {
                    bring_menu(at)
                }
                run(Job::List)
            }));
        } else {
            self.island_state(State::Rest);
            self.area.worker = Some(items::spawn(READY, move || run(job)));
        }
    }
    /// Show the power choices in the Tray tab, or go back to the apps.
    pub fn power_panel(&mut self) {
        if !self.bar.writable {
            return;
        }
        let tray = &mut self.island_mut().tray;
        tray.power = !tray.power;
        tray.armed = None;
        self.mark_notches()
    }
    /// A power choice was clicked. One that ends work asks for a second
    /// click on the same choice first.
    pub fn power_choice(&mut self, i: usize) {
        use platform_win::hardware::{Action, Power};
        let Some(&(name, _, _, twice)) = island::POWER.get(i).filter(|_| self.bar.writable) else {
            return;
        };
        let kind = match name {
            "Lock" => Power::Lock,
            "Sleep" => Power::Sleep,
            "Sign out" => Power::SignOut,
            "Restart" => Power::Restart,
            "Shut down" => Power::ShutDown,
            "Display off" => Power::DisplayOff,
            _ => return,
        };
        let tray = &mut self.island_mut().tray;
        if !tray.power {
            return;
        }
        if twice && tray.armed != Some(i) {
            (tray.armed, tray.armed_at) = (Some(i), now());
            return self.mark_notches();
        }
        // The second half of a double click ends nobody's work.
        if twice && now() - tray.armed_at < crate::menu::ONE_PRESS {
            return;
        }
        self.island_state(State::Rest);
        self.quick_action(Action::Power {
            kind,
            confirmed: true,
        })
    }
    /// Collect a finished job without waiting for its message.
    pub fn poll_tray(&mut self) {
        if self.area.worker.as_ref().is_some_and(|t| t.is_finished()) {
            self.tray_ready()
        }
    }
    // The pointer can move to another monitor while Explorer is reading.
    fn tray_screen(&self) -> Option<usize> {
        self.screens.iter().position(|screen| {
            screen.notch_wanted
                && screen
                    .notch
                    .as_ref()
                    .is_some_and(|(_, n)| n.state == State::Expanded && n.tab == 4)
        })
    }
    pub fn tray_ready(&mut self) {
        let Some(task) = self.area.worker.take() else {
            return;
        };
        let requested = std::mem::take(&mut self.area.requested);
        let Some(Ok(reply)) = task.join() else {
            if requested {
                self.tray_response(false);
                return;
            }
            let on_tray = self.tray_screen();
            if let Some(at) = on_tray.filter(|_| self.area.entries.is_none()) {
                self.screens[at].island_mut().tray.status = "Windows tray unavailable";
                self.mark_notches();
            } else if on_tray.is_some() || self.island().state == State::Rest {
                self.notice("Couldn’t reach that tray icon. Try again.");
            }
            return;
        };
        match reply {
            Reply::List(keys) => {
                let revision = self.area.revision;
                self.tray_list(keys);
                // Only an explicit refresh needs an acknowledgement when
                // the list did not change. Status changes are not settings.
                if requested && revision == self.area.revision {
                    self.tray_response(true);
                }
            }
            // An activation closes the Notch. Only read again if the user
            // reopened the tray while the worker was busy.
            Reply::Activated => self.refresh_tray(),
        }
    }
    fn tray_list(&mut self, mut keys: IconList) {
        let mut seen = HashSet::new();
        let mut names = Vec::new();
        keys.retain(|(key, _)| {
            let name = label(&key.name);
            if key.chevron || name.is_empty() {
                return false;
            }
            if seen.insert(name.to_lowercase()) {
                names.push(name.to_owned());
            }
            true
        });
        if self.area.names != names || self.area.unavailable {
            self.area.names = names;
            self.tray_response(true);
        }
        self.area.visible.clear();
        if self.tray_screen().is_none() {
            self.area.entries = None;
            return;
        }
        self.area.entries = Some(
            keys.into_iter()
                .map(|(key, native)| {
                    let icon_id = match_icon(&self.bar.inventory.apps, &key.name).map(|app| {
                        if let Some(cache) = &mut self.bar.icons {
                            cache.request(app, false);
                        }
                        app.id.clone()
                    });
                    Entry {
                        key,
                        icon_id,
                        native,
                    }
                })
                .collect(),
        );
        self.sync_tray_icons();
    }
    pub fn sync_tray_icons(&mut self) {
        let Some(entries) = &self.area.entries else {
            return;
        };
        let Some(at) = self.tray_screen() else {
            return;
        };
        let visible = ordered(entries, &self.bar.prefs);
        let changed = self.area.visible != visible;
        self.area.visible = visible;
        let rows = self
            .area
            .visible
            .iter()
            .map(|&i| {
                let row = &entries[i];
                let icon = row.native.clone().or_else(|| {
                    self.bar
                        .icons
                        .as_ref()
                        .and_then(|c| c.images.get(row.icon_id.as_ref()?))
                        .cloned()
                });
                island::TrayApp {
                    status: row
                        .key
                        .name
                        .split(LINE_ENDS)
                        .skip(1)
                        .map(str::trim)
                        .find(|s| !s.is_empty())
                        .unwrap_or(if row.key.overflow {
                            "Hidden tray icon"
                        } else {
                            "System tray"
                        })
                        .chars()
                        .take(80)
                        .collect(),
                    name: label(&row.key.name).to_owned(),
                    icon,
                }
            })
            .collect();
        let notch = self.screens[at].island_mut();
        // A press on a row must never release onto a replacement app.
        if changed && matches!(notch.pressed, Some(island::Control::TrayItem(..))) {
            notch.pressed = None;
        }
        let tray = &mut notch.tray;
        tray.rows = rows;
        // Preserve the page after a menu or a preferences change if it still exists.
        tray.page = tray
            .page
            .min(tray.rows.len().div_ceil(PAGE).saturating_sub(1));
        tray.status = "";
        self.mark_notches();
    }
}

#[test]
fn cached_icons_require_a_word_boundary() {
    let amd = CachedIcon {
        stem: "radeonsoftware".into(),
        tooltip: String::new(),
        subkey: String::new(),
    };
    assert!(amd.score("AMD Software: Adrenalin Edition") > 0);
    assert_eq!(amd.score("AMD Softwarehouse"), 0);
    assert_eq!(amd.score("Other"), 0);
}
/// The message of the last look at the tray comes while the next one runs.
#[test]
fn a_late_message_waits_for_no_look() {
    let _com = events::Apartment::enter();
    let mut app = App::new(false).unwrap();
    app.area.worker = Some(items::spawn(WM_NULL, || {
        std::thread::sleep(Duration::from_secs(2));
        Ok(Reply::List(vec![]))
    }));
    let took = events::hand_over(&mut app, &[READY]);
    assert!(took < 1. && app.area.worker.is_some(), "{took}");
}
#[test]
fn notification_crop_skips_blank_cells() {
    let mut bytes = vec![0; 24 * 24 * 4];
    assert!(icon_cell(&bytes, 24).is_none());
    for y in 6..18 {
        for x in 6..18 {
            bytes[(24 * y + x) * 4] = 160;
        }
    }
    let icon = icon_cell(&bytes, 24).unwrap();
    assert_eq!(icon.width, 14);
    assert_eq!(icon.pixels[3], 0);
    assert_eq!(icon.pixels[(14 * 7 + 7) * 4 + 3], 255);
}
#[test]
#[ignore = "Requires Explorer's notification area"]
fn inspect_notification_providers() {
    let start = std::time::Instant::now();
    let Reply::List(rows) = run(Job::List).unwrap() else {
        unreachable!()
    };
    assert!(rows
        .iter()
        .all(|(row, _)| !row.chevron && !label(&row.name).is_empty()));
    // Check an expected app without writing a list of running apps to the log.
    if let Ok(needle) = std::env::var("SABLE_EXPECT_TRAY_ICON") {
        let matching = rows
            .iter()
            .filter(|(key, _)| {
                label(&key.name)
                    .to_lowercase()
                    .contains(&needle.to_lowercase())
            })
            .collect::<Vec<_>>();
        assert!(!matching.is_empty(), "expected tray icon is missing");
        println!(
            "Expected app matches {} · with image {}",
            matching.len(),
            matching.iter().filter(|r| r.1.is_some()).count()
        );
    }
    println!(
        "Explorer icons {} · native images {} · live registrations {} · time {:?}",
        rows.len(),
        rows.iter().filter(|r| r.1.is_some()).count(),
        rows.iter().filter(|r| r.0.registration.is_some()).count(),
        start.elapsed()
    );
}

#[cfg(test)]
mod tests;
