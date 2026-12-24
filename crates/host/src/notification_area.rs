//! Explorer owns notification icons. Enumerate only its notification area and
//! invoke its accessibility providers without simulating mouse clicks.
use super::*;
use windows::{
    core::{w, Interface, PCWSTR},
    Win32::UI::Accessibility::*,
};

fn with_explorer<T>(read: impl FnOnce(&IUIAutomation) -> Result<T>) -> Result<T> {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let result =
            CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
                .and_then(|uia| {
                    if let Ok(a) = uia.cast::<IUIAutomation2>() {
                        let _ = a.SetConnectionTimeout(800);
                        let _ = a.SetTransactionTimeout(800);
                        // On by default, and gives the keyboard to the
                        // taskbar for every icon that is worked.
                        let _ = a.SetAutoSetFocus(false);
                    }
                    read(&uia)
                });
        CoUninitialize();
        result
    }
}
fn elements(
    a: &IUIAutomation,
    mut visit: impl FnMut(IUIAutomationElement, bool, bool, HWND),
) -> Result<()> {
    unsafe {
        let condition = a.CreateTrueCondition()?;
        for (class, overflow) in [
            (w!("Shell_TrayWnd"), false),
            (w!("TopLevelWindowForOverflowXamlIsland"), true),
            (w!("NotifyIconOverflowWindow"), true),
        ] {
            let Ok(h) = FindWindowW(class, PCWSTR::null()) else {
                continue;
            };
            let bridge = FindWindowExW(
                Some(h),
                None,
                w!("Windows.UI.Composition.DesktopWindowContentBridge"),
                PCWSTR::null(),
            )
            .ok();
            let legacy = FindWindowExW(Some(h), None, w!("TrayNotifyWnd"), PCWSTR::null()).ok();
            if !overflow && bridge.is_none() && legacy.is_none() {
                continue;
            }
            let Ok(root) = a.ElementFromHandle(bridge.or(legacy).unwrap_or(h)) else {
                continue;
            };
            let Ok(list) = root.FindAll(TreeScope_Descendants, &condition) else {
                continue;
            };
            for i in 0..list.Length()?.min(512) {
                if let Ok(el) = list.GetElement(i) {
                    visit(
                        el,
                        bridge.is_none()
                            && (legacy.is_some() || class == w!("NotifyIconOverflowWindow")),
                        overflow,
                        h,
                    );
                }
            }
        }
        Ok(())
    }
}

pub const READY: u32 = WM_APP + 34;
#[derive(Clone, PartialEq, Eq)]
struct Key {
    name: String,
    id: String,
    overflow: bool,
    chevron: bool,
}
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
/// Use the cache for images only, never to decide what is running or clickable.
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
fn tray_snapshots(rows: &mut IconList) {
    use windows::{
        core::{HSTRING, PWSTR},
        Win32::System::Registry::*,
    };
    if rows.iter().all(|r| r.1.is_some()) {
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
            let tooltip = label(&get(w!("InitialTooltip"))).to_lowercase();
            index.push(CachedIcon {
                subkey,
                stem,
                tooltip,
            });
        }
        for (item, img) in rows.iter_mut().filter(|r| r.1.is_none()) {
            let Some((_, best)) = index
                .iter()
                .map(|c| (c.score(&item.name), c))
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
struct Entry {
    key: Key,
    native: Option<std::sync::Arc<Image>>,
    icon_id: Option<String>,
}
#[derive(Default)]
pub struct Area {
    entries: Vec<Entry>,
    worker: Option<live::Worker<Result<IconList>>>,
}
enum Job {
    List,
    Hidden,
    Activate(Key, bool),
}
fn run(job: Job) -> Result<IconList> {
    with_explorer(|a| unsafe {
        let mut icons = vec![];
        elements(a, |el, legacy, overflow, hwnd| {
            let class = el.CurrentClassName().unwrap_or_default().to_string();
            let id = el.CurrentAutomationId().unwrap_or_default().to_string();
            let button = class == "SystemTray.NormalButton" || class == "SystemTray.NotifyIconView";
            let chevron = !overflow
                && ((button && id == "SystemTrayIcon")
                    || class == "SystemTray.ChevronIconView"
                    || (legacy && id == "1502"));
            let item = (button && (id == "NotifyItemIcon" || overflow))
                || (legacy && el.CurrentControlType().ok() == Some(UIA_ButtonControlTypeId));
            if (!item && !chevron) || el.CurrentIsEnabled().is_ok_and(|v| !v.as_bool()) {
                return;
            }
            let name = el.CurrentName().unwrap_or_default().to_string();
            if name.trim().is_empty() && !chevron {
                return;
            }
            icons.push((
                Key {
                    name,
                    id,
                    overflow,
                    chevron,
                },
                (el, hwnd),
            ));
        })?;
        let mut menu = false;
        let selected = match job {
            Job::List => {
                let mut rows: IconList = icons
                    .into_iter()
                    .filter(|(k, _)| !k.chevron)
                    .map(|(k, (el, hwnd))| (k, explorer_icon(&el, hwnd)))
                    .collect();
                tray_snapshots(&mut rows);
                return Ok(rows);
            }
            Job::Hidden => icons.iter().position(|(k, _)| k.chevron),
            Job::Activate(ref key, context) => {
                menu = context;
                let mut matches = icons.iter().enumerate().filter(|(_, (k, _))| k == key);
                matches
                    .next()
                    .filter(|_| matches.next().is_none())
                    .map(|(i, _)| i)
            }
        };
        let Some(i) = selected else {
            return Err(E_FAIL.into());
        };
        let el = &icons[i].1 .0;
        // The person has just clicked in Sable, so Sable may let the app of
        // this icon come forward. A menu that is not in front does not close
        // with a click beside it.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        if menu {
            if el
                .cast::<IUIAutomationElement3>()
                .and_then(|v| v.ShowContextMenu())
                .is_err()
            {
                // Some providers only implement the keyboard context menu. Never
                // send the key unless the icon actually owns keyboard focus.
                el.SetFocus()?;
                if !a.CompareElements(el, &a.GetFocusedElement()?)?.as_bool() {
                    return Err(E_FAIL.into());
                }
                let keys = [KEYBD_EVENT_FLAGS(0), KEYEVENTF_KEYUP].map(|flags| INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VK_APPS,
                            dwFlags: flags,
                            ..Default::default()
                        },
                    },
                });
                if SendInput(&keys, size_of::<INPUT>() as i32) != 2 {
                    return Err(E_FAIL.into());
                }
            }
        } else if let Ok(pattern) =
            el.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
        {
            pattern.Invoke()?;
        } else {
            el.GetCurrentPatternAs::<IUIAutomationLegacyIAccessiblePattern>(
                UIA_LegacyIAccessiblePatternId,
            )?
            .DoDefaultAction()?;
        }
        Ok(Vec::new())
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
fn label(name: &str) -> &str {
    name.trim().lines().next().unwrap_or("").trim()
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
    pub fn refresh_tray(&mut self) {
        if !self.bar.writable || self.area.worker.is_some() {
            return;
        }
        self.area.entries.clear();
        self.island_mut().tray = island::TrayPanel {
            status: "Reading Windows tray…",
            ..Default::default()
        };
        self.area.worker = Some(items::spawn(READY, || run(Job::List)));
    }
    pub fn tray_action(&mut self, item: Option<(usize, bool)>) {
        if !self.bar.writable || self.area.worker.is_some() {
            return;
        }
        let job = match item {
            Some((i, menu)) => {
                let Some(row) = self.area.entries.get(i) else {
                    return;
                };
                Job::Activate(row.key.clone(), menu)
            }
            None => Job::Hidden,
        };
        if matches!(job, Job::Hidden) {
            // Opening the overflow is always a user action. Keep the notch available
            // for its newly exposed entries while the native menu is present.
            self.area.worker = Some(items::spawn(READY, move || {
                run(Job::Hidden)?;
                for _ in 0..5 {
                    std::thread::sleep(Duration::from_millis(70));
                    let rows = run(Job::List)?;
                    if rows.iter().any(|(k, _)| k.overflow) {
                        return Ok(rows);
                    }
                }
                run(Job::List)
            }));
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
    pub fn tray_ready(&mut self) {
        let Some(task) = self.area.worker.take() else {
            return;
        };
        let Some(Ok(keys)) = task.join() else {
            if self.island().state == State::Expanded && self.island().tab == 4 {
                self.island_mut().tray.status = "Windows tray unavailable";
                self.mark_notches();
            } else if self.island().state == State::Rest {
                self.notice("Couldn’t reach that tray icon. Try again.");
            }
            return;
        };
        if self.island().state != State::Expanded || self.island().tab != 4 {
            return;
        }
        // A list read again after an app's menu keeps the page it was on.
        let pages = keys.len().div_ceil(6).max(1);
        let tray = &mut self.island_mut().tray;
        tray.page = tray.page.min(pages - 1);
        self.area.entries = keys
            .into_iter()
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
            .collect();
        self.sync_tray_icons();
    }
    pub fn sync_tray_icons(&mut self) {
        if !self
            .screens
            .get(self.notch_at)
            .and_then(|s| s.notch.as_ref())
            .is_some_and(|(_, n)| n.state == State::Expanded && n.tab == 4)
        {
            return;
        }
        let rows = self
            .area
            .entries
            .iter()
            .map(|row| {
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
                        .trim()
                        .lines()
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
        let tray = &mut self.island_mut().tray;
        tray.rows = rows;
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
        Ok(vec![])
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
    let rows = run(Job::List).unwrap();
    assert!(rows
        .iter()
        .all(|(row, _)| !row.chevron && !label(&row.name).is_empty()));
    println!(
        "Explorer icons {} · native images {}",
        rows.len(),
        rows.iter().filter(|r| r.1.is_some()).count()
    );
}
