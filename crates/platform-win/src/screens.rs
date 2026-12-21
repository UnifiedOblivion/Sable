//! The displays the shell draws on: which are connected, how to recognise
//! one again after it has been unplugged, and whether a full-screen app
//! covers it. Nothing here asks a monitor anything over DDC/CI: names come
//! from the display configuration Windows already holds.
use super::*;
use serde::{Deserialize, Serialize};
use windows::Win32::Devices::Display::*;

/// What a display is remembered by. The device path names the monitor on
/// its connector, the EDID identity names the model, and the friendly name
/// is what the user reads. A saved key is matched in that order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MonitorKey {
    pub edid: String,
    pub path: String,
    pub name: String,
}
impl MonitorKey {
    /// The index of the display this key names, by path, then EDID, then
    /// name. An empty field never matches.
    pub fn resolve(&self, keys: &[MonitorKey]) -> Option<usize> {
        let by = |field: fn(&MonitorKey) -> &str| {
            let want = field(self);
            keys.iter()
                .position(|k| !want.is_empty() && field(k) == want)
        };
        by(|k| &k.path)
            .or_else(|| by(|k| &k.edid))
            .or_else(|| by(|k| &k.name))
    }
}
/// One active path of the display configuration.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Target {
    /// The GDI device, such as `\\.\DISPLAY1`.
    pub device: String,
    pub key: MonitorKey,
    pub hz: f64,
}
fn wide(s: &[u16]) -> String {
    String::from_utf16_lossy(s.split(|v| *v == 0).next().unwrap_or_default())
}
/// The model identity an EDID carries: three letters for the maker and the
/// product code, such as `ACR0A1F`.
pub fn edid_id(manufacturer: u16, product: u16) -> String {
    // The maker is three five-bit letters, stored high byte first.
    let m = manufacturer.swap_bytes();
    let letter = |shift: u16| (b'A' - 1 + ((m >> shift) & 31) as u8) as char;
    let letters = [letter(10), letter(5), letter(0)];
    if m == 0 || letters.iter().any(|c| !c.is_ascii_uppercase()) {
        return String::new();
    }
    format!("{}{product:04X}", letters.iter().collect::<String>())
}
/// The monitors Windows is driving now, by GDI device. One query of the
/// display configuration, and no conversation with any monitor.
pub fn targets() -> Vec<Target> {
    unsafe {
        let (mut paths, mut modes) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes).0 != 0 {
            return vec![];
        }
        let mut path = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
        let mut mode = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
        if QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut paths,
            path.as_mut_ptr(),
            &mut modes,
            mode.as_mut_ptr(),
            None,
        )
        .0 != 0
        {
            return vec![];
        }
        path.truncate(paths as usize);
        path.iter()
            .filter_map(|p| {
                let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                    header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                        r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                        size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                        adapterId: p.sourceInfo.adapterId,
                        id: p.sourceInfo.id,
                    },
                    ..Default::default()
                };
                if DisplayConfigGetDeviceInfo(&mut source.header) != 0 {
                    return None;
                }
                let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                    header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                        r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                        size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                        adapterId: p.targetInfo.adapterId,
                        id: p.targetInfo.id,
                    },
                    ..Default::default()
                };
                let key = if DisplayConfigGetDeviceInfo(&mut target.header) == 0 {
                    // The third flag bit, `edidIdsValid`, says the EDID
                    // identity is valid. The two below it are about the name.
                    let valid = target.flags.Anonymous.value & 4 != 0;
                    MonitorKey {
                        edid: if valid {
                            edid_id(target.edidManufactureId, target.edidProductCodeId)
                        } else {
                            String::new()
                        },
                        path: wide(&target.monitorDevicePath),
                        name: wide(&target.monitorFriendlyDeviceName),
                    }
                } else {
                    MonitorKey::default()
                };
                let rate = p.targetInfo.refreshRate;
                let hz = if rate.Denominator == 0 {
                    0.
                } else {
                    rate.Numerator as f64 / rate.Denominator as f64
                };
                Some(Target {
                    device: wide(&source.viewGdiDeviceName),
                    key,
                    hz,
                })
            })
            .collect()
    }
}
/// Every monitor of the desktop with what Windows says of its place. The
/// handles are for this one pass: a display change invalidates them.
pub(crate) fn handles() -> Vec<(HMONITOR, MONITORINFOEXW)> {
    unsafe extern "system" fn collect(
        h: HMONITOR,
        _: HDC,
        _: *mut RECT,
        l: LPARAM,
    ) -> windows::core::BOOL {
        (*(l.0 as *mut Vec<HMONITOR>)).push(h);
        true.into()
    }
    let mut handles: Vec<HMONITOR> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(collect),
            LPARAM((&raw mut handles) as isize),
        );
    }
    handles
        .into_iter()
        .filter_map(|h| unsafe {
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            GetMonitorInfoW(h, (&raw mut info).cast())
                .as_bool()
                .then_some((h, info))
        })
        .collect()
}
/// One connected display, as a layout pass sees it.
#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    pub key: MonitorKey,
    /// The name to show: the monitor's own, or its place on the desktop.
    pub name: String,
    pub screen: RECT,
    pub work: RECT,
    pub scale: f32,
    pub primary: bool,
}
impl Display {
    pub fn monitor(&self) -> Monitor {
        Monitor {
            work: self.work,
            screen: self.screen,
            scale: self.scale,
        }
    }
}
/// The connected displays, the primary first and the rest left to right.
pub fn displays() -> Vec<Display> {
    displays_for(&targets())
}
/// Resolve the desktop geometry against the same active paths used to set
/// frame rates. This also avoids two driver queries during sign-in.
pub fn displays_for(targets: &[Target]) -> Vec<Display> {
    let mut list = handles();
    list.sort_by_key(|(_, info)| {
        (
            info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY == 0,
            info.monitorInfo.rcMonitor.left,
            info.monitorInfo.rcMonitor.top,
        )
    });
    list.into_iter()
        .enumerate()
        .map(|(index, (handle, info))| {
            let device = wide(&info.szDevice);
            let primary = info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0;
            let mut key = targets
                .iter()
                .find(|t| t.device == device)
                .map(|t| t.key.clone())
                .unwrap_or_default();
            let name = hardware::monitor_name(&key.name, "", index, primary);
            if key.path.is_empty() && key.edid.is_empty() && key.name.is_empty() {
                // No configuration entry, as under Remote Desktop. The GDI
                // device is all there is to tell this display by.
                key.name = device
            }
            let (mut x, mut y) = (96, 96);
            let _ = unsafe { GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut x, &mut y) };
            Display {
                key,
                name,
                screen: info.monitorInfo.rcMonitor,
                work: info.monitorInfo.rcWork,
                scale: x.max(48) as f32 / 96.,
                primary,
            }
        })
        .collect()
}
fn area(a: RECT, b: RECT) -> i64 {
    let w = (a.right.min(b.right) - a.left.max(b.left)).max(0) as i64;
    let h = (a.bottom.min(b.bottom) - a.top.max(b.top)).max(0) as i64;
    w * h
}
/// The display most of a rectangle is on.
pub fn display_of(rect: RECT, screens: &[RECT]) -> Option<usize> {
    screens
        .iter()
        .enumerate()
        .map(|(i, s)| (area(rect, *s), i))
        .filter(|(a, _)| *a > 0)
        .max_by_key(|(a, i)| (*a, std::cmp::Reverse(*i)))
        .map(|(_, i)| i)
}
/// The display holding a point.
pub fn display_at(x: i32, y: i32, screens: &[RECT]) -> Option<usize> {
    screens
        .iter()
        .position(|s| x >= s.left && x < s.right && y >= s.top && y < s.bottom)
}
/// The display the user is working on: the one holding the foreground
/// window, else the one under the pointer, else the first.
pub fn active(screens: &[RECT]) -> usize {
    active_after_switch(screens, None)
}

/// An Alt+Tab popup belongs to Explorer. Keep a surface that follows focus
/// on its previous display until Windows activates the chosen app.
pub fn active_after_switch(screens: &[RECT], previous: Option<usize>) -> usize {
    unsafe {
        let foreground = GetForegroundWindow();
        if let Some(i) = previous.filter(|i| *i < screens.len()) {
            // Focus can briefly be unassigned between the two applications.
            if foreground.is_invalid() {
                return i;
            }
            let mut class = [0u16; 64];
            let n = GetClassNameW(foreground, &mut class).max(0) as usize;
            if is_switcher(&class[..n]) {
                return i;
            }
        }
        let mut r = RECT::default();
        if !foreground.is_invalid()
            && !IsIconic(foreground).as_bool()
            && GetWindowRect(foreground, &mut r).is_ok()
        {
            if let Some(i) = display_of(r, screens) {
                return i;
            }
        }
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_ok() {
            if let Some(i) = display_at(pt.x, pt.y, screens) {
                return i;
            }
        }
    }
    0
}

pub fn pointer(screens: &[RECT]) -> Option<usize> {
    let mut pt = POINT::default();
    unsafe {
        GetCursorPos(&mut pt).ok()?;
    }
    display_at(pt.x, pt.y, screens)
}

/// What the full-screen check knows of one top-level window.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    /// The window as drawn, without its invisible resize borders.
    pub rect: RECT,
    pub style: u32,
    pub ex_style: u32,
    pub class: String,
    pub visible: bool,
    pub minimized: bool,
    pub cloaked: bool,
    /// One of the shell's own windows.
    pub own: bool,
}
impl Seen {
    /// A window the user is looking at. The desktop itself, anything hidden
    /// or minimized, the shell's own surfaces and click-through or
    /// never-activated overlays (a game overlay, a recorder's frame) are not.
    pub fn real(&self) -> bool {
        self.visible
            && !self.minimized
            && !self.cloaked
            && !self.own
            && self.ex_style & (WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0) == 0
            && !DESKTOP.contains(&self.class.as_str())
            && !SWITCHERS.contains(&self.class.as_str())
            && self.rect.right > self.rect.left
            && self.rect.bottom > self.rect.top
    }
    /// Whether the window fills a display edge to edge. A maximized window
    /// with a title bar is an ordinary window, even where an auto-hidden
    /// taskbar lets it reach the screen edge.
    pub fn fills(&self, screen: RECT) -> bool {
        let captioned = self.style & WS_CAPTION.0 == WS_CAPTION.0;
        let maximized = self.style & WS_MAXIMIZE.0 != 0;
        self.rect.left <= screen.left
            && self.rect.top <= screen.top
            && self.rect.right >= screen.right
            && self.rect.bottom >= screen.bottom
            && !(captioned && maximized)
    }
}
/// For each display, whether the topmost real window on it is full screen.
/// `windows` runs from the top of the window order down, and is read only
/// as far as it takes to settle every display.
pub fn covered(screens: &[RECT], windows: impl IntoIterator<Item = Seen>) -> Vec<bool> {
    coverage(screens, windows)
        .into_iter()
        .map(|c| c.0)
        .collect()
}
fn coverage(screens: &[RECT], windows: impl IntoIterator<Item = Seen>) -> Vec<(bool, bool)> {
    let mut found: Vec<Option<(bool, bool)>> = vec![None; screens.len()];
    for w in windows {
        if found.iter().all(Option::is_some) {
            break;
        }
        if !w.real() {
            continue;
        }
        for (slot, screen) in found.iter_mut().zip(screens) {
            if slot.is_none() && area(w.rect, *screen) > 0 {
                *slot = Some((w.fills(*screen), w.style & WS_MAXIMIZE.0 != 0))
            }
        }
    }
    found.into_iter().map(|f| f.unwrap_or_default()).collect()
}
fn window_rect(h: HWND) -> RECT {
    let mut rect = RECT::default();
    unsafe {
        if DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut rect).cast(),
            size_of::<RECT>() as u32,
        )
        .is_err()
        {
            let _ = GetWindowRect(h, &mut rect);
        }
    }
    rect
}
const DESKTOP: &[&str] = &[
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
];
// Windows 11 briefly activates ForegroundStaging before its monitor-sized
// Alt+Tab popup. Look past the switcher even while it fades out.
const SWITCHERS: &[&str] = &[
    "ForegroundStaging",
    "XamlExplorerHostIslandWindow",
    "MultitaskingViewFrame",
    "TaskSwitcherWnd",
];
fn class_in(class: &[u16], names: &[&str]) -> bool {
    names
        .iter()
        .any(|s| class.len() == s.len() && class.iter().copied().eq(s.bytes().map(u16::from)))
}
fn is_switcher(class: &[u16]) -> bool {
    class_in(class, SWITCHERS)
}
fn is_shell_class(class: &[u16]) -> bool {
    class_in(class, DESKTOP) || is_switcher(class)
}
fn see_real(h: HWND, own_pid: u32) -> Option<Seen> {
    unsafe {
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
            return None;
        }
        let ex_style = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        if ex_style & (WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0) != 0 {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == own_pid {
            return None;
        }
        let mut class = [0u16; 64];
        let n = GetClassNameW(h, &mut class).max(0) as usize;
        if is_shell_class(&class[..n]) {
            return None;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        if cloaked != 0 {
            return None;
        }
        let rect = window_rect(h);
        if rect.right <= rect.left || rect.bottom <= rect.top {
            return None;
        }
        Some(Seen {
            rect,
            style: GetWindowLongW(h, GWL_STYLE) as u32,
            ex_style,
            class: String::new(),
            visible: true,
            minimized: false,
            cloaked: false,
            own: false,
        })
    }
}
/// Whether one window fills the display it is on, edge to edge. The
/// display is looked up for this one question and not kept.
pub fn fills_its_display(h: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
            return false;
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut info).as_bool() {
            return false;
        }
        let style = GetWindowLongW(h, GWL_STYLE) as u32;
        let captioned = style & WS_CAPTION.0 == WS_CAPTION.0;
        let maximized = style & WS_MAXIMIZE.0 != 0;
        if captioned && maximized {
            return false;
        }
        let rect = window_rect(h);
        let screen = info.rcMonitor;
        rect.left <= screen.left
            && rect.top <= screen.top
            && rect.right >= screen.right
            && rect.bottom >= screen.bottom
    }
}
/// For each display, whether a full-screen app covers it now. One walk of
/// the window order, read lazily: it stops once every display is settled.
pub fn fullscreen(screens: &[RECT]) -> Vec<bool> {
    window_coverage(screens).into_iter().map(|c| c.0).collect()
}
pub fn window_coverage(screens: &[RECT]) -> Vec<(bool, bool)> {
    unsafe extern "system" fn collect(h: HWND, l: LPARAM) -> windows::core::BOOL {
        (*(l.0 as *mut Vec<HWND>)).push(h);
        true.into()
    }
    let mut all: Vec<HWND> = Vec::with_capacity(256);
    let own_pid = unsafe {
        let _ = EnumWindows(Some(collect), LPARAM((&raw mut all) as isize));
        GetCurrentProcessId()
    };
    coverage(
        screens,
        all.into_iter().filter_map(|h| see_real(h, own_pid)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key(edid: &str, path: &str, name: &str) -> MonitorKey {
        MonitorKey {
            edid: edid.into(),
            path: path.into(),
            name: name.into(),
        }
    }
    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left,
            top,
            right,
            bottom,
        }
    }
    /// A saved display is found again by its connector path, then by its
    /// model, then by its name, and otherwise not at all.
    #[test]
    fn monitor_key_resolution() {
        let live = [
            key("ACR0A1F", r"\\?\DISPLAY#ACR0A1F#a", "ED273UR"),
            key("AUS27F9", r"\\?\DISPLAY#AUS27F9#b", "XG270HU"),
            key("AUS27F9", r"\\?\DISPLAY#AUS27F9#c", "XG270HU"),
        ];
        // The path wins, also between two monitors of one model.
        assert_eq!(live[2].resolve(&live), Some(2));
        assert_eq!(live[1].resolve(&live), Some(1));
        // Moved to another port: the path is new, the model still matches.
        let moved = key("ACR0A1F", r"\\?\DISPLAY#ACR0A1F#z", "ED273UR");
        assert_eq!(moved.resolve(&live), Some(0));
        // A key with only a name, as a hand-edited file might hold.
        assert_eq!(key("", "", "XG270HU").resolve(&live), Some(1));
        // The model outranks the name.
        assert_eq!(key("ACR0A1F", "", "XG270HU").resolve(&live), Some(0));
        // Unknown, or empty: no match, and the caller falls back to Primary.
        assert_eq!(key("DEL4321", r"\\?\gone", "U2720Q").resolve(&live), None);
        assert_eq!(MonitorKey::default().resolve(&live), None);
        // An empty field never matches an empty field.
        let blank = [MonitorKey::default(), key("", "", "ED273UR")];
        assert_eq!(key("", "", "ED273UR").resolve(&blank), Some(1));
        assert_eq!(key("X", "", "").resolve(&blank), None);
        // The key survives a state file.
        let text = serde_json::to_string(&live[0]).unwrap();
        assert_eq!(serde_json::from_str::<MonitorKey>(&text).unwrap(), live[0]);
        assert_eq!(
            serde_json::from_str::<MonitorKey>(r#"{"name":"ED273UR"}"#).unwrap(),
            key("", "", "ED273UR")
        );
    }
    #[test]
    fn edid_identity() {
        // ACR is 00001 00011 10010, stored high byte first.
        assert_eq!(edid_id(0x7204, 0x0a1f), "ACR0A1F");
        assert_eq!(edid_id(0, 0x1234), "");
        assert_eq!(edid_id(0xffff, 1), "");
    }
    fn window(rect: RECT) -> Seen {
        Seen {
            rect,
            style: WS_POPUP.0 | WS_VISIBLE.0,
            visible: true,
            class: "App".into(),
            ..Default::default()
        }
    }
    #[test]
    fn alt_tab_keeps_the_underlying_app_in_charge_of_each_display() {
        let main = rect(0, 0, 2560, 1440);
        let other = rect(-2560, 0, 0, 1440);
        let screens = [main, other];
        let maximized = Seen {
            style: (WS_OVERLAPPEDWINDOW | WS_MAXIMIZE | WS_VISIBLE).0,
            ..window(main)
        };
        for class in [
            "ForegroundStaging",
            "XamlExplorerHostIslandWindow",
            "MultitaskingViewFrame",
            "TaskSwitcherWnd",
        ] {
            // The Windows 11 switcher is an activating, monitor-sized popup.
            let switcher = Seen {
                class: class.into(),
                ex_style: (WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP).0,
                ..window(main)
            };
            assert_eq!(
                coverage(
                    &screens,
                    [switcher.clone(), maximized.clone(), window(other)]
                ),
                [(false, true), (true, false)],
                "{class}"
            );
            let native = class.encode_utf16().collect::<Vec<_>>();
            assert!(is_switcher(&native));
            assert!(is_shell_class(&native));
            assert_eq!(covered(&screens, [switcher.clone()]), [false, false]);
            assert_eq!(covered(&screens, [switcher, window(main)]), [true, false]);
        }
        // The same styles on a borderless app still count.
        let game = Seen {
            ex_style: (WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP).0,
            ..window(main)
        };
        assert_eq!(covered(&screens, [game]), [true, false]);
    }
    /// The topmost real window on a display decides. Overlays, the desktop,
    /// hidden windows and the shell's own surfaces never do.
    #[test]
    fn fullscreen_and_overlays() {
        let left = rect(0, 0, 2560, 1440);
        let right = rect(2560, 0, 5120, 1440);
        let screens = [left, right];
        let game = window(left);
        let browser = Seen {
            rect: rect(2600, 40, 4000, 1200),
            style: (WS_OVERLAPPEDWINDOW | WS_VISIBLE).0,
            ..window(right)
        };
        // A game on the left, a browser on the right.
        assert_eq!(
            covered(&screens, [game.clone(), browser.clone()]),
            [true, false]
        );
        // Nothing open: neither display is covered.
        assert_eq!(covered(&screens, []), [false, false]);
        // Discord's and Steam's overlays are click-through or never
        // activated and span the screen. They hide nothing.
        for ex in [
            WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0 | WS_EX_TOPMOST.0,
            WS_EX_NOACTIVATE.0 | WS_EX_TOPMOST.0,
            WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0,
        ] {
            let overlay = Seen {
                ex_style: ex,
                ..window(right)
            };
            assert!(!overlay.real());
            assert_eq!(
                covered(&screens, [overlay.clone(), browser.clone()]),
                [false, false]
            );
            // Over a real full-screen app the overlay changes nothing.
            let over_game = Seen {
                rect: left,
                ..overlay
            };
            assert_eq!(covered(&screens, [over_game, game.clone()]), [true, false]);
        }
        // The desktop, cloaked, minimized, hidden and own windows are
        // skipped, whatever their size.
        for skipped in [
            Seen {
                class: "Progman".into(),
                ..window(left)
            },
            Seen {
                class: "WorkerW".into(),
                ..window(left)
            },
            Seen {
                cloaked: true,
                ..window(left)
            },
            Seen {
                minimized: true,
                ..window(left)
            },
            Seen {
                visible: false,
                ..window(left)
            },
            Seen {
                own: true,
                ..window(left)
            },
            window(rect(10, 10, 10, 500)),
        ] {
            assert!(!skipped.real(), "{skipped:?}");
            assert_eq!(covered(&screens, [skipped]), [false, false])
        }
        // A maximized window with a title bar is not full screen, even
        // where it reaches every edge. Without the title bar it is.
        let maximized = Seen {
            style: (WS_OVERLAPPEDWINDOW | WS_MAXIMIZE | WS_VISIBLE).0,
            ..window(left)
        };
        assert!(!maximized.fills(left));
        let borderless = Seen {
            style: (WS_POPUP | WS_MAXIMIZE | WS_VISIBLE).0,
            ..window(left)
        };
        assert!(borderless.fills(left));
        assert_eq!(
            coverage(&screens, [maximized.clone(), browser.clone()]),
            [(false, true), (false, false)]
        );
        assert_eq!(
            coverage(&screens, [window(right), maximized.clone()]),
            [(false, true), (true, false)]
        );
        assert_eq!(covered(&screens, [maximized]), [false, false]);
        // A window a pixel short of an edge is not full screen.
        assert!(!window(rect(0, 0, 2560, 1439)).fills(left));
        assert!(window(rect(-8, -8, 2568, 1448)).fills(left));
        // A small window above a full-screen one is what the user sees
        // first on that display.
        let note = window(rect(100, 100, 400, 300));
        assert_eq!(covered(&screens, [note, game.clone()]), [false, false]);
        // One window across both displays covers both.
        let wall = window(rect(0, 0, 5120, 1440));
        assert_eq!(covered(&screens, [wall]), [true, true]);
        // Each display is judged on its own.
        let video = window(right);
        assert_eq!(covered(&screens, [browser, video, game]), [true, false]);
    }
    #[test]
    fn display_lookup() {
        let screens = [rect(0, 0, 2560, 1440), rect(2560, 0, 5120, 1440)];
        assert_eq!(display_at(10, 10, &screens), Some(0));
        assert_eq!(display_at(2560, 700, &screens), Some(1));
        assert_eq!(display_at(-1, 0, &screens), None);
        // Most of the window decides.
        assert_eq!(display_of(rect(2000, 0, 2900, 500), &screens), Some(0));
        assert_eq!(display_of(rect(2400, 0, 3900, 500), &screens), Some(1));
        assert_eq!(display_of(rect(9000, 0, 9100, 50), &screens), None);
    }
    /// The live desktop: at least one display, exactly one primary, every
    /// key usable, and a read that changes nothing.
    #[test]
    fn live_displays() {
        let list = displays();
        assert!(!list.is_empty());
        assert_eq!(list.iter().filter(|d| d.primary).count(), 1);
        assert!(list[0].primary);
        let keys: Vec<_> = list.iter().map(|d| d.key.clone()).collect();
        for (i, d) in list.iter().enumerate() {
            assert!(!d.name.is_empty() && d.scale >= 0.5);
            assert!(d.screen.right > d.screen.left && d.work.bottom > d.work.top);
            // Every display finds itself again.
            assert_eq!(d.key.resolve(&keys), Some(i), "{:?}", d.key);
        }
        let rects: Vec<_> = list.iter().map(|d| d.screen).collect();
        assert!(active(&rects) < list.len());
        assert_eq!(fullscreen(&rects).len(), list.len());
    }
}
