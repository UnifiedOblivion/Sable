//! Gated text insertion into the previously focused non-elevated window.
//!
//! Captures the foreground window's identity (HWND, PID, process creation time,
//! image name, and elevation) at voice key-down. Before pasting, re-verifies the
//! target is still focused, has the same identity, and is non-elevated. If any
//! check fails — or if `InsertMode::CopyOnly` is selected — places the text on
//! the clipboard with an explicit reason for the Notch Glance pill.
//!
//! Never executes `SendInput` or touches the real clipboard when unarmed.

use crate::clipboard::{self, ClipboardSnapshot};
use crate::preferences::InsertBehavior;
use crate::{hardware, times, Process, Target};
use std::time::{Duration, Instant};
use windows::core::PWSTR;
use windows::Win32::Foundation::{CloseHandle, E_ACCESSDENIED, HANDLE, HWND};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken,
    QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN,
    VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_V,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, IsWindowVisible,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertMode {
    Paste,
    CopyOnly,
}

/// Clipboard paste can submit a command even though Sable sends no Return
/// key. Editors with embedded consoles are ambiguous at the window level.
pub fn line_sensitive(process: &str) -> bool {
    let exe = process
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(
        exe.strip_suffix(".exe").unwrap_or(&exe),
        "cmd"
            | "conhost"
            | "openconsole"
            | "windowsterminal"
            | "windowsterminalpreview"
            | "windows terminal"
            | "wt"
            | "pwsh"
            | "powershell"
            | "powershell_ise"
            | "bash"
            | "wsl"
            | "mintty"
            | "wezterm"
            | "wezterm-gui"
            | "alacritty"
            | "warp"
            | "warpterminal"
            | "putty"
            | "kitty"
            | "conemu"
            | "conemu64"
            | "hyper"
            | "tabby"
            | "ssh"
            | "rio"
            | "ghostty"
            | "mobaxterm"
            | "securecrt"
    )
}

pub fn embedded_terminal(process: &str) -> bool {
    let exe = process
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    exe.starts_with("t3 code")
        || exe.starts_with("t3code")
        || matches!(
            exe.trim_end_matches(".exe"),
            "code"
                | "vs code"
                | "code - insiders"
                | "vscodium"
                | "codium"
                | "cursor"
                | "windsurf"
                | "cursor nightly"
                | "cursor - insiders"
                | "zed"
                | "devenv"
                | "idea64"
                | "pycharm64"
                | "rustrover64"
                | "rider64"
                | "clion64"
                | "goland64"
                | "webstorm64"
                | "phpstorm64"
                | "studio64"
                | "antigravity"
                | "kiro"
        )
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FieldLines {
    #[default]
    Unknown,
    Single,
    Multiple,
}

impl FieldLines {
    pub fn at_focus(focus: &windows::Win32::UI::Accessibility::IUIAutomationElement) -> Self {
        let class = unsafe { focus.CurrentClassName() }
            .unwrap_or_default()
            .to_string();
        Self::classify(&class, native_single_line())
    }
    pub fn classify(class: &str, native_single: bool) -> Self {
        let class = class.to_ascii_lowercase();
        if native_single
            || class.contains("ghostty")
            || class.contains("xterm")
            || class.contains("terminal")
            || matches!(
                class.as_str(),
                "consolewindowclass" | "cascadia_hosting_window_class" | "mintty"
            )
        {
            Self::Single
        } else if [
            "native-edit-context",
            "monaco",
            "codemirror",
            "editor",
            "textarea",
            "prosemirror",
            "chat-input",
            "scintilla",
        ]
        .iter()
        .any(|s| class.contains(s))
        {
            Self::Multiple
        } else if matches!(class.as_str(), "input" | "textbox") {
            Self::Single
        } else {
            Self::Unknown
        }
    }
    pub fn for_paste<'a>(
        self,
        process: &str,
        multiline_selection: bool,
        text: &'a str,
    ) -> std::borrow::Cow<'a, str> {
        if self.restricts(process, multiline_selection) {
            one_line(text).into()
        } else {
            text.into()
        }
    }
    pub fn restricts(self, process: &str, multiline_selection: bool) -> bool {
        line_sensitive(process)
            || self == Self::Single
            || self == Self::Unknown && embedded_terminal(process) && !multiline_selection
    }
}

fn native_single_line() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetGUIThreadInfo, GetWindowLongW, ES_MULTILINE, GUITHREADINFO, GWL_STYLE,
    };
    let mut info = GUITHREADINFO {
        cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        if GetGUIThreadInfo(0, &mut info).is_err() || info.hwndFocus.is_invalid() {
            return false;
        }
        let mut buf = [0u16; 32];
        let n = GetClassNameW(info.hwndFocus, &mut buf) as usize;
        let class = String::from_utf16_lossy(&buf[..n]).to_ascii_lowercase();
        matches!(
            class.as_str(),
            "consolewindowclass" | "cascadia_hosting_window_class" | "mintty"
        ) || (class == "edit" || class.starts_with("richedit"))
            && GetWindowLongW(info.hwndFocus, GWL_STYLE) & ES_MULTILINE == 0
    }
}

/// No text, title, name or selection is read. This check also applies
/// when screen context is off and when focus moved within an editor.
pub fn focused_lines() -> FieldLines {
    use windows::core::Interface;
    use windows::Win32::{
        System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER},
        UI::Accessibility::{CUIAutomation8, IUIAutomation, IUIAutomation2},
    };
    fn read() -> windows::core::Result<FieldLines> {
        unsafe {
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            let limits: IUIAutomation2 = uia.cast()?;
            limits.SetAutoSetFocus(false)?;
            limits.SetConnectionTimeout(200)?;
            limits.SetTransactionTimeout(200)?;
            let focus = uia.GetFocusedElement()?;
            Ok(FieldLines::at_focus(&focus))
        }
    }
    read().unwrap_or_else(|_| FieldLines::classify("", native_single_line()))
}

pub fn one_line(text: &str) -> String {
    text.split(['\r', '\n', '\u{85}', '\u{2028}', '\u{2029}'])
        .map(str::trim_end)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

impl From<InsertBehavior> for InsertMode {
    fn from(b: InsertBehavior) -> Self {
        match b {
            InsertBehavior::Paste => Self::Paste,
            InsertBehavior::CopyOnly => Self::CopyOnly,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyReason {
    CopyOnly,
    ElevatedApp,
    FocusChanged,
    NoTarget,
    ModifiersHeld,
    ClipboardBusy,
}

impl CopyReason {
    pub fn notice(self) -> &'static str {
        match self {
            Self::CopyOnly => "Copied",
            Self::ElevatedApp => "Copied (elevated app)",
            Self::FocusChanged => "Copied (focus changed)",
            Self::NoTarget => "Copied (no target)",
            Self::ModifiersHeld => "Copied (keys held)",
            Self::ClipboardBusy => "Clipboard busy",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertOutcome {
    Inserted,
    Copied(CopyReason),
}

impl InsertOutcome {
    pub fn notice(self) -> &'static str {
        match self {
            Self::Inserted => "Inserted",
            Self::Copied(r) => r.notice(),
        }
    }
}

/// Snapshot of the focused window's identity at voice key-down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowIdentity {
    pub hwnd: isize,
    pub pid: u32,
    pub birth: u64,
    pub process: String,
    pub elevated: bool,
    pub focus_target: Option<Target>,
}

impl WindowIdentity {
    /// Capture the current foreground window's identity, process creation time,
    /// executable path, and elevation state.
    pub fn capture() -> Option<Self> {
        let hwnd = unsafe { GetForegroundWindow() };
        inspect_window(hwnd)
    }

    /// Inspect a specific top-level window's current identity and process metadata.
    pub fn inspect(hwnd: HWND) -> Option<Self> {
        inspect_window(hwnd)
    }

    /// True if `other` names the exact same live window instance and process.
    pub fn matches(&self, other: &Self) -> bool {
        self.hwnd == other.hwnd
            && self.pid == other.pid
            && self.birth == other.birth
            && self.process == other.process
            && self.elevated == other.elevated
    }
}

fn self_elevated() -> bool {
    static SELF: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SELF.get_or_init(|| unsafe { token_elevated(GetCurrentProcess()).unwrap_or(false) })
}

/// Whether a program runs above this one, as an administrator's does, so that
/// Windows keeps its windows from Sable. One that does not say counts as so.
pub(crate) fn above(process: HANDLE) -> bool {
    !self_elevated() && unsafe { token_elevated(process) }.unwrap_or(true)
}

unsafe fn token_elevated(process: HANDLE) -> Option<bool> {
    let mut token = HANDLE::default();
    OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
    let mut e = TOKEN_ELEVATION::default();
    let mut len = 0u32;
    let ok = GetTokenInformation(
        token,
        TokenElevation,
        Some((&raw mut e).cast()),
        size_of::<TOKEN_ELEVATION>() as u32,
        &mut len,
    )
    .is_ok();
    let _ = CloseHandle(token);
    ok.then_some(e.TokenIsElevated != 0)
}

fn process_image(process: HANDLE) -> String {
    unsafe {
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        if QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok()
        {
            String::from_utf16_lossy(&buf[..len as usize])
        } else {
            String::new()
        }
    }
}

fn inspect_window(hwnd: HWND) -> Option<WindowIdentity> {
    unsafe {
        if hwnd.is_invalid() || !IsWindowVisible(hwnd).as_bool() {
            return None;
        }
        let mut cloak = 0i32;
        if DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&raw mut cloak).cast(), 4).is_ok()
            && cloak != 0
        {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == GetCurrentProcessId() {
            return None;
        }
        let focus_target = Target::capture();
        match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            Ok(h) => {
                let proc_handle = Process(h);
                let birth = times(proc_handle.0).map(|t| t.0).unwrap_or(0);
                let process = process_image(proc_handle.0);
                let mut token = HANDLE::default();
                let elevated = match OpenProcessToken(proc_handle.0, TOKEN_QUERY, &mut token) {
                    Ok(()) => {
                        let _ = CloseHandle(token);
                        token_elevated(proc_handle.0).unwrap_or(false)
                    }
                    Err(e) if e.code() == E_ACCESSDENIED => true,
                    Err(_) => false,
                };
                Some(WindowIdentity {
                    hwnd: hwnd.0 as isize,
                    pid,
                    birth,
                    process,
                    elevated,
                    focus_target,
                })
            }
            // Unelevated process cannot open an elevated/protected process handle.
            Err(e) if e.code() == E_ACCESSDENIED => Some(WindowIdentity {
                hwnd: hwnd.0 as isize,
                pid,
                birth: 0,
                process: String::new(),
                elevated: true,
                focus_target: None,
            }),
            Err(_) => None,
        }
    }
}

/// Injectable OS boundary so gated insertion is unit-tested and proven without
/// ever touching the real desktop clipboard or sending real keystrokes.
pub trait InsertBackend {
    fn field_lines(&self) -> FieldLines {
        if self.single_line_field() {
            FieldLines::Single
        } else {
            FieldLines::Unknown
        }
    }
    fn multiline_selection(&self) -> bool {
        false
    }
    fn single_line_field(&self) -> bool {
        false
    }
    fn self_is_elevated(&self) -> bool;
    fn current_window(&self) -> Option<WindowIdentity>;
    fn wait_modifiers_released(&mut self) -> bool;
    fn snapshot_clipboard(&mut self) -> Option<ClipboardSnapshot>;
    fn write_clipboard(&mut self, text: &str, private: bool) -> bool;
    fn restore_clipboard(&mut self, snap: &ClipboardSnapshot) -> bool;
    fn clipboard_sequence(&self) -> u32;
    fn send_ctrl_v(&mut self) -> bool;
    fn wait_after_paste(&mut self, ms: u64);
}

/// Core gated insertion algorithm shared between production and tests/proofs.
pub fn insert_with_backend(
    captured: Option<&WindowIdentity>,
    text: &str,
    mode: InsertMode,
    backend: &mut impl InsertBackend,
) -> InsertOutcome {
    if mode == InsertMode::CopyOnly {
        let ok = backend.write_clipboard(text, false);
        return InsertOutcome::Copied(if ok {
            CopyReason::CopyOnly
        } else {
            CopyReason::ClipboardBusy
        });
    }

    let Some(target) = captured else {
        let ok = backend.write_clipboard(text, false);
        return InsertOutcome::Copied(if ok {
            CopyReason::NoTarget
        } else {
            CopyReason::ClipboardBusy
        });
    };

    let self_elevated = backend.self_is_elevated();
    let uipi_blocked = |w: &WindowIdentity| w.elevated && !self_elevated;

    if uipi_blocked(target) {
        let ok = backend.write_clipboard(text, false);
        return InsertOutcome::Copied(if ok {
            CopyReason::ElevatedApp
        } else {
            CopyReason::ClipboardBusy
        });
    }

    let Some(current) = backend.current_window() else {
        let ok = backend.write_clipboard(text, false);
        return InsertOutcome::Copied(if ok {
            CopyReason::FocusChanged
        } else {
            CopyReason::ClipboardBusy
        });
    };

    if uipi_blocked(&current) {
        let ok = backend.write_clipboard(text, false);
        return InsertOutcome::Copied(if ok {
            CopyReason::ElevatedApp
        } else {
            CopyReason::ClipboardBusy
        });
    }

    if !target.matches(&current) {
        let ok = backend.write_clipboard(text, false);
        return InsertOutcome::Copied(if ok {
            CopyReason::FocusChanged
        } else {
            CopyReason::ClipboardBusy
        });
    }

    if !backend.wait_modifiers_released() {
        let ok = backend.write_clipboard(text, false);
        return InsertOutcome::Copied(if ok {
            CopyReason::ModifiersHeld
        } else {
            CopyReason::ClipboardBusy
        });
    }

    // The target may have changed since transcription, and a snippet or
    // even a Raw take can carry a line break. Copy-only keeps the original.
    let flat;
    let text = if text.contains(['\n', '\r', '\u{85}', '\u{2028}', '\u{2029}']) {
        flat =
            backend
                .field_lines()
                .for_paste(&current.process, backend.multiline_selection(), text);
        flat.as_ref()
    } else {
        text
    };
    let snap = backend.snapshot_clipboard();
    if !backend.write_clipboard(text, true) {
        return InsertOutcome::Copied(CopyReason::ClipboardBusy);
    }
    let seq = backend.clipboard_sequence();

    // Final identity re-verification immediately before emitting synthetic Ctrl+V.
    let still_same = backend
        .current_window()
        .is_some_and(|now_win| target.matches(&now_win) && !uipi_blocked(&now_win));
    if !still_same {
        // Leave text on clipboard visibly for user paste instead of injecting into wrong window.
        let _ = backend.write_clipboard(text, false);
        return InsertOutcome::Copied(CopyReason::FocusChanged);
    }

    if !backend.send_ctrl_v() {
        let _ = backend.write_clipboard(text, false);
        return InsertOutcome::Copied(CopyReason::CopyOnly);
    }

    backend.wait_after_paste(60);

    // Restore the user's prior clipboard only if nothing else modified it in the meantime.
    if let Some(snap) = snap {
        if backend.clipboard_sequence() == seq {
            backend.restore_clipboard(&snap);
        }
    }

    InsertOutcome::Inserted
}

fn key_held(vk: VIRTUAL_KEY) -> bool {
    unsafe { (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 }
}

fn key_input(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

struct WinInsertBackend {
    owner: HWND,
    multiline_selection: bool,
}

impl InsertBackend for WinInsertBackend {
    fn multiline_selection(&self) -> bool {
        self.multiline_selection
    }
    fn field_lines(&self) -> FieldLines {
        focused_lines()
    }
    fn self_is_elevated(&self) -> bool {
        self_elevated()
    }

    fn current_window(&self) -> Option<WindowIdentity> {
        WindowIdentity::capture()
    }

    fn wait_modifiers_released(&mut self) -> bool {
        if !hardware::armed() {
            return true;
        }
        let t0 = Instant::now();
        let mods = [
            VK_LWIN,
            VK_RWIN,
            VK_LMENU,
            VK_RMENU,
            VK_LSHIFT,
            VK_RSHIFT,
            VK_LCONTROL,
            VK_RCONTROL,
        ];
        while mods.iter().any(|&k| key_held(k)) {
            if t0.elapsed() >= Duration::from_millis(650) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(8));
        }
        true
    }

    fn snapshot_clipboard(&mut self) -> Option<ClipboardSnapshot> {
        if !hardware::armed() {
            return None;
        }
        clipboard::snapshot(self.owner)
    }

    fn write_clipboard(&mut self, text: &str, private: bool) -> bool {
        if !hardware::armed() {
            // Unarmed proofs/tests never modify the real user clipboard.
            return true;
        }
        clipboard::text_with_flags(self.owner, text, private).is_ok()
    }

    fn restore_clipboard(&mut self, snap: &ClipboardSnapshot) -> bool {
        if !hardware::armed() {
            return true;
        }
        clipboard::restore(self.owner, snap)
    }

    fn clipboard_sequence(&self) -> u32 {
        if !hardware::armed() {
            return 0;
        }
        clipboard::sequence()
    }

    fn send_ctrl_v(&mut self) -> bool {
        if !hardware::armed() {
            // Hard safety gate: never emit SendInput in proofs or tests.
            return false;
        }
        let inputs = [
            key_input(VK_CONTROL, false),
            key_input(VK_V, false),
            key_input(VK_V, true),
            key_input(VK_CONTROL, true),
        ];
        let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
        sent as usize == inputs.len()
    }

    fn wait_after_paste(&mut self, ms: u64) {
        if hardware::armed() {
            std::thread::sleep(Duration::from_millis(ms));
        }
    }
}

/// Insert dictated text using gated window identity verification and safe
/// clipboard snapshot/restore. When unarmed (proofs/tests), never emits
/// `SendInput` or writes to the real system clipboard.
pub fn insert_text(
    owner: HWND,
    captured: Option<&WindowIdentity>,
    text: &str,
    mode: InsertMode,
    multiline_selection: bool,
) -> InsertOutcome {
    let mut backend = WinInsertBackend {
        owner,
        multiline_selection,
    };
    insert_with_backend(captured, text, mode, &mut backend)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct MockBackend {
        self_elevated: bool,
        current: Option<WindowIdentity>,
        mods_ok: bool,
        clipboard_text: String,
        clipboard_private: bool,
        seq: u32,
        ctrl_v_calls: u32,
        restored: bool,
        bump_seq_on_paste: bool,
        pasted: Option<String>,
        single_line: bool,
    }

    impl MockBackend {
        fn new(win: Option<WindowIdentity>, prior_clip: &str) -> Self {
            Self {
                self_elevated: false,
                current: win,
                mods_ok: true,
                clipboard_text: prior_clip.into(),
                clipboard_private: false,
                seq: 10,
                ctrl_v_calls: 0,
                restored: false,
                bump_seq_on_paste: false,
                pasted: None,
                single_line: false,
            }
        }
    }

    impl InsertBackend for MockBackend {
        fn single_line_field(&self) -> bool {
            self.single_line
        }
        fn self_is_elevated(&self) -> bool {
            self.self_elevated
        }
        fn current_window(&self) -> Option<WindowIdentity> {
            self.current.clone()
        }
        fn wait_modifiers_released(&mut self) -> bool {
            self.mods_ok
        }
        fn snapshot_clipboard(&mut self) -> Option<ClipboardSnapshot> {
            Some(ClipboardSnapshot {
                items: vec![(13, self.clipboard_text.as_bytes().to_vec())],
            })
        }
        fn write_clipboard(&mut self, text: &str, private: bool) -> bool {
            self.clipboard_text = text.to_owned();
            self.clipboard_private = private;
            self.seq += 1;
            true
        }
        fn restore_clipboard(&mut self, snap: &ClipboardSnapshot) -> bool {
            if let Some((_, bytes)) = snap.items.first() {
                self.clipboard_text = String::from_utf8_lossy(bytes).into_owned();
            }
            self.restored = true;
            self.seq += 1;
            true
        }
        fn clipboard_sequence(&self) -> u32 {
            self.seq
        }
        fn send_ctrl_v(&mut self) -> bool {
            self.ctrl_v_calls += 1;
            self.pasted = Some(self.clipboard_text.clone());
            if self.bump_seq_on_paste {
                self.seq += 1;
                self.clipboard_text = "user copied something else".into();
            }
            true
        }
        fn wait_after_paste(&mut self, _ms: u64) {}
    }

    fn sample_window(hwnd: isize, pid: u32, elevated: bool) -> WindowIdentity {
        WindowIdentity {
            hwnd,
            pid,
            birth: 123456789,
            process: r"C:\Windows\System32\notepad.exe".into(),
            elevated,
            focus_target: None,
        }
    }

    #[test]
    fn pasting_into_a_shell_never_sends_a_line_break() {
        for app in [
            "cmd.exe",
            "WindowsTerminal.exe",
            "pwsh",
            "wezterm-gui",
            "Code.exe",
            "T3 Code",
            "Claude",
            "Codex",
            "ChatGPT",
        ] {
            let mut target = sample_window(1, 42, false);
            target.process = app.into();
            let mut b = MockBackend::new(Some(target.clone()), "");
            let text = "one\r\ntwo\nthree\u{2028}four";
            let desktop = matches!(app, "Claude" | "Codex" | "ChatGPT");
            insert_with_backend(Some(&target), text, InsertMode::Paste, &mut b);
            assert_eq!(
                b.pasted.as_deref(),
                Some(if desktop { text } else { "one two three four" })
            );
            assert!(b.restored);
            b.single_line = true;
            insert_with_backend(Some(&target), text, InsertMode::Paste, &mut b);
            assert_eq!(b.pasted.as_deref(), Some("one two three four"));
            insert_with_backend(Some(&target), text, InsertMode::CopyOnly, &mut b);
            assert_eq!(b.clipboard_text, text);
            assert_eq!(b.ctrl_v_calls, 2);
        }
    }

    #[test]
    fn classify_fields_without_reading_their_contents() {
        for app in ["T3 Code", "Code.exe", "Cursor"] {
            for (class, expected) in [
                ("xterm-helper-textarea", FieldLines::Single),
                ("monaco-editor", FieldLines::Multiple),
                ("chat-input", FieldLines::Multiple),
                ("", FieldLines::Unknown),
                ("input", FieldLines::Single),
                ("contenteditable", FieldLines::Unknown),
            ] {
                let field = FieldLines::classify(class, false);
                assert_eq!(field, expected);
                assert_eq!(field.restricts(app, false), field != FieldLines::Multiple);
                assert_eq!(field.restricts(app, true), field == FieldLines::Single);
                assert!(field.restricts("pwsh", true));
            }
        }
    }

    #[test]
    fn safe_target_inserts_and_restores_clipboard() {
        let target = sample_window(0x1001, 4242, false);
        let mut backend = MockBackend::new(Some(target.clone()), "prior clipboard text");
        let outcome = insert_with_backend(
            Some(&target),
            "Hello Sable",
            InsertMode::Paste,
            &mut backend,
        );
        assert_eq!(outcome, InsertOutcome::Inserted);
        assert_eq!(backend.ctrl_v_calls, 1);
        assert!(backend.restored);
        assert_eq!(backend.clipboard_text, "prior clipboard text");
    }

    #[test]
    fn elevated_target_falls_back_to_copy_with_reason() {
        let target = sample_window(0x1002, 5000, true);
        let mut backend = MockBackend::new(Some(target.clone()), "prior");
        let outcome =
            insert_with_backend(Some(&target), "Admin text", InsertMode::Paste, &mut backend);
        assert_eq!(outcome, InsertOutcome::Copied(CopyReason::ElevatedApp));
        assert_eq!(outcome.notice(), "Copied (elevated app)");
        assert_eq!(backend.ctrl_v_calls, 0);
        assert_eq!(backend.clipboard_text, "Admin text");
        assert!(!backend.clipboard_private);
    }

    #[test]
    fn focus_change_falls_back_to_copy_with_reason() {
        let captured = sample_window(0x1001, 4242, false);
        let different = sample_window(0x2002, 9999, false);
        let mut backend = MockBackend::new(Some(different), "prior");
        let outcome = insert_with_backend(
            Some(&captured),
            "Draft note",
            InsertMode::Paste,
            &mut backend,
        );
        assert_eq!(outcome, InsertOutcome::Copied(CopyReason::FocusChanged));
        assert_eq!(outcome.notice(), "Copied (focus changed)");
        assert_eq!(backend.ctrl_v_calls, 0);
        assert_eq!(backend.clipboard_text, "Draft note");
    }

    #[test]
    fn copy_only_mode_never_sends_paste() {
        let target = sample_window(0x1001, 4242, false);
        let mut backend = MockBackend::new(Some(target.clone()), "prior");
        let outcome = insert_with_backend(
            Some(&target),
            "Just copy",
            InsertMode::CopyOnly,
            &mut backend,
        );
        assert_eq!(outcome, InsertOutcome::Copied(CopyReason::CopyOnly));
        assert_eq!(outcome.notice(), "Copied");
        assert_eq!(backend.ctrl_v_calls, 0);
        assert_eq!(backend.clipboard_text, "Just copy");
    }

    #[test]
    fn clipboard_not_clobbered_if_user_copies_during_paste_wait() {
        let target = sample_window(0x1001, 4242, false);
        let mut backend = MockBackend::new(Some(target.clone()), "prior");
        backend.bump_seq_on_paste = true;
        let outcome =
            insert_with_backend(Some(&target), "Dictated", InsertMode::Paste, &mut backend);
        assert_eq!(outcome, InsertOutcome::Inserted);
        assert!(!backend.restored);
        assert_eq!(backend.clipboard_text, "user copied something else");
    }

    #[test]
    fn unarmed_win_backend_never_sends_input() {
        assert!(!hardware::armed());
        let mut backend = WinInsertBackend {
            owner: HWND::default(),
            multiline_selection: false,
        };
        assert!(!backend.send_ctrl_v());
        assert!(backend.snapshot_clipboard().is_none());
    }
}
