//! A single Z-order snapshot for a held Alt+Tab. No process or disk lookups.
use super::*;
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;

pub struct SwitchWindow {
    pub raw: usize,
    pub pid: u32,
    pub title: String,
    pub minimized: bool,
}

fn candidate(style: u32, owned: bool, modal: bool, class: &str) -> bool {
    style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) == 0
        && (!owned || modal || style & WS_EX_APPWINDOW.0 != 0)
        && !matches!(
            class,
            hands::POPUP
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Progman"
                | "WorkerW"
                | "#32768"
        )
}

struct Snapshot {
    display: Option<HMONITOR>,
    minimized: bool,
    private: bool,
    windows: Vec<SwitchWindow>,
}

impl Snapshot {
    unsafe fn read(&self, h: HWND) -> Option<SwitchWindow> {
        let raw = h.0 as usize;
        if !IsWindowVisible(h).as_bool()
            || !IsWindowEnabled(h).as_bool()
            || folders::held(raw as isize)
            || self
                .display
                .is_some_and(|d| MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) != d)
        {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        if pid == GetCurrentProcessId() || pid == 0 || GetWindowTextLengthW(h) <= 0 {
            return None;
        }
        let owner = GetWindow(h, GW_OWNER).ok();
        // A modal dialog takes the place of the disabled window behind it.
        let modal =
            owner.is_some_and(|o| !IsWindowEnabled(o).as_bool() && GetLastActivePopup(o) == h);
        if !candidate(
            GetWindowLongW(h, GWL_EXSTYLE) as u32,
            owner.is_some(),
            modal,
            &hands::class(h),
        ) {
            return None;
        }
        let minimized = IsIconic(h).as_bool();
        if minimized && !self.minimized || !window_ok(raw, pid) {
            return None;
        }
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(h, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4).ok()?;
        if cloaked != 0 {
            return None;
        }
        let title = if self.private {
            String::new()
        } else {
            let mut text = [0u16; 256];
            let n = GetWindowTextW(h, &mut text).max(0) as usize;
            String::from_utf16_lossy(&text[..n])
        };
        Some(SwitchWindow {
            raw,
            pid,
            title,
            minimized,
        })
    }
}

/// The first entry is nearest the front. Keep this order until Alt is released.
pub fn switch_windows(
    foreground: usize,
    one_display: bool,
    minimized: bool,
    private: bool,
) -> Vec<SwitchWindow> {
    unsafe extern "system" fn visit(h: HWND, p: LPARAM) -> BOOL {
        let snapshot = &mut *(p.0 as *mut Snapshot);
        if let Some(row) = snapshot.read(h) {
            snapshot.windows.push(row);
        }
        BOOL(1)
    }
    unsafe {
        let display =
            one_display.then(|| MonitorFromWindow(HWND(foreground as _), MONITOR_DEFAULTTOPRIMARY));
        let mut snapshot = Snapshot {
            display,
            minimized,
            private,
            windows: Vec::new(),
        };
        let _ = EnumWindows(Some(visit), LPARAM(&raw mut snapshot as isize));
        snapshot.windows
    }
}

#[test]
fn switcher_excludes_shell_helpers_and_keeps_owned_app_windows_and_modal_questions() {
    assert!(candidate(0, false, false, "Main"));
    assert!(candidate(0, true, true, "#32770"));
    assert!(candidate(WS_EX_APPWINDOW.0, true, false, "Editor"));
    assert!(!candidate(0, true, false, "Floating"));
    for style in [WS_EX_TOOLWINDOW, WS_EX_NOACTIVATE] {
        assert!(!candidate(style.0, false, false, "Floating"));
    }
    for class in ["WorkerW", "Shell_TrayWnd", hands::POPUP, "#32768"] {
        assert!(!candidate(0, false, false, class));
    }
}
