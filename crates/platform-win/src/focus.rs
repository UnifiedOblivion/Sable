use super::*;
use windows::Win32::Security::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    root: HWND,
    field: HWND,
    pid: u32,
    birth: u64,
}
#[derive(PartialEq, Debug)]
pub enum Outcome {
    Copied,
    PasteSent,
    Restored,
}
fn inspect(root: HWND) -> Option<Target> {
    unsafe {
        if root.is_invalid() || !IsWindowVisible(root).as_bool() {
            return None;
        }
        let mut cloak = 0i32;
        DwmGetWindowAttribute(root, DWMWA_CLOAKED, (&raw mut cloak).cast(), 4).ok()?;
        if cloak != 0 {
            return None;
        }
        let mut pid = 0;
        let thread = GetWindowThreadProcessId(root, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            return None;
        }
        let p = Process(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let mut token = HANDLE::default();
        OpenProcessToken(p.0, TOKEN_QUERY, &mut token).ok()?;
        let token = Process(token);
        let mut elevated = TOKEN_ELEVATION::default();
        let mut len = 0;
        GetTokenInformation(
            token.0,
            TokenElevation,
            Some((&raw mut elevated).cast()),
            4,
            &mut len,
        )
        .ok()?;
        if elevated.TokenIsElevated != 0 {
            return None;
        }
        let mut gui = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        GetGUIThreadInfo(thread, &mut gui).ok()?;
        let mut owner = 0;
        GetWindowThreadProcessId(gui.hwndFocus, Some(&mut owner));
        if owner != pid || GetAncestor(gui.hwndFocus, GA_ROOT) != root {
            return None;
        }
        Some(Target {
            root,
            field: gui.hwndFocus,
            pid,
            birth: times(p.0).ok()?.0,
        })
    }
}
impl Target {
    pub fn context(self) -> u64 {
        self.birth ^ self.pid as u64
    }
    pub fn capture() -> Option<Self> {
        inspect(unsafe { GetForegroundWindow() })
    }
    fn matches(self, current: Option<Self>) -> bool {
        current == Some(self)
    }
    fn can_restore(self, foreground: HWND, shell: HWND, observed: Option<Self>) -> bool {
        (foreground == shell || foreground == self.root) && self.matches(observed)
    }
    pub fn restore(self, shell: HWND, paste: bool) -> Outcome {
        unsafe {
            let fg = GetForegroundWindow();
            if !self.can_restore(fg, shell, inspect(self.root)) {
                return Outcome::Copied;
            }
            if !SetForegroundWindow(self.root).as_bool() || !self.matches(Self::capture()) {
                return Outcome::Copied;
            }
            if !paste {
                return Outcome::Restored;
            }
            // Directly address the captured edit control. Never inject global keystrokes.
            let mut class = [0u16; 64];
            let n = GetClassNameW(self.field, &mut class);
            let name = String::from_utf16_lossy(&class[..n as usize]).to_ascii_lowercase();
            if !(name == "edit" || name.starts_with("richedit"))
                || !IsWindowEnabled(self.field).as_bool()
                || GetWindowLongW(self.field, GWL_STYLE) & ES_READONLY != 0
                || !self.matches(Self::capture())
            {
                return Outcome::Copied;
            }
            if SendMessageTimeoutW(
                self.field,
                WM_PASTE,
                WPARAM(0),
                LPARAM(0),
                SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT,
                120,
                None,
            )
            .0 == 0
            {
                Outcome::Copied
            } else {
                Outcome::PasteSent
            }
        }
    }
}
/// Put text on the clipboard. One writer serves text, pictures and files.
pub fn copy(owner: HWND, text: &str) -> Result<()> {
    crate::clipboard::text(owner, text)
}
#[test]
fn safe_identity() {
    let t = Target {
        root: HWND(1usize as _),
        field: HWND(2usize as _),
        pid: 4,
        birth: 40,
    };
    let shell = HWND(3usize as _);
    assert!(t.can_restore(shell, shell, Some(t)));
    assert!(!t.can_restore(HWND(4usize as _), shell, Some(t)));
    assert!(!t.can_restore(shell, shell, None));
    assert!(t.matches(Some(t)));
    assert!(!t.matches(None));
    for other in [
        Target {
            root: HWND::default(),
            ..t
        },
        Target {
            field: HWND::default(),
            ..t
        },
        Target { pid: 5, ..t },
        Target { birth: 41, ..t },
    ] {
        assert!(!t.matches(Some(other)))
    }
}
