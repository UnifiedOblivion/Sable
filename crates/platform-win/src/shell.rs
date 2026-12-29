//! Shell calls can wait for a person (elevation or a security warning).
//! Call from a worker, keeping its owner alive through the handoff.
use std::sync::OnceLock;
use windows::{
    core::{w, Result, HSTRING, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::Threading::GetCurrentThreadId,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

static PROMPT: OnceLock<(u32, u32)> = OnceLock::new();

pub fn report_prompts(message: u32) {
    let _ = PROMPT.set((unsafe { GetCurrentThreadId() }, message));
}

/// A dialog must not disable the Dock, or depend on Search staying visible.
/// Its owner lives on the calling STA. Only take activation for an explicit
/// elevation request, while Windows still recognises the initiating click.
pub(crate) struct Owner(pub HWND);
impl Owner {
    pub fn new(admin: bool) -> Self {
        unsafe {
            let window = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
                w!("STATIC"),
                w!("Sable"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                None,
                None,
            )
            .unwrap_or_default();
            if admin {
                if let Some(&(thread, msg)) = PROMPT.get() {
                    let _ = PostThreadMessageW(thread, msg, WPARAM(0), LPARAM(0));
                }
                if !window.is_invalid() {
                    let _ = ShowWindow(window, SW_SHOW);
                    let _ = SetForegroundWindow(window);
                }
            }
            Self(window)
        }
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }
}

pub fn open(path: &str, args: &str, cwd: &str, admin: bool) -> Result<()> {
    let (file, parameters, directory) =
        (HSTRING::from(path), HSTRING::from(args), HSTRING::from(cwd));
    let owner = Owner::new(admin);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // Suppress shell error boxes. Windows still performs its security checks.
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        hwnd: owner.0,
        lpVerb: if admin { w!("runas") } else { w!("open") },
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(parameters.as_ptr()),
        lpDirectory: if cwd.is_empty() {
            PCWSTR::null()
        } else {
            PCWSTR(directory.as_ptr())
        },
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }
}
