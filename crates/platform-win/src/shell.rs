//! Shell calls can wait for a person (elevation or a security warning).
//! Call from a worker, keeping its owner alive through the handoff.
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    OnceLock,
};
use windows::{
    core::{w, Result, HSTRING, PCWSTR},
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, WPARAM},
        System::Threading::GetCurrentThreadId,
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

static PROMPT: OnceLock<(u32, u32)> = OnceLock::new();

pub fn report_prompts(message: u32) {
    let _ = PROMPT.set((unsafe { GetCurrentThreadId() }, message));
}

#[derive(Clone, Copy)]
pub enum Prompt {
    Security,
    Administrator,
    Setting,
    Ended,
}

fn prompting(kind: Prompt, owner: usize) {
    if let Some(&(thread, msg)) = PROMPT.get() {
        unsafe {
            let _ = PostThreadMessageW(thread, msg, WPARAM(kind as usize), LPARAM(owner as isize));
        }
    }
}

// An ordinary open may need an answer too. Report a modal dialog when
// Windows disables its owner, without announcing every successful launch.
unsafe extern "system" fn owner_message(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_ENABLE && w.0 == 0 {
        prompting(Prompt::Security, id);
    }
    unsafe {
        if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(hwnd, Some(owner_message), id);
        }
        DefSubclassProc(hwnd, msg, w, l)
    }
}

/// A dialog must not disable the Dock, or depend on Search staying visible.
/// Its owner lives on the calling STA. Only take activation for an explicit
/// elevation request, while Windows still recognises the initiating click.
pub(crate) struct Owner(pub HWND, usize);
impl Owner {
    pub fn new(kind: Prompt) -> Self {
        // Windows can reuse a window handle before the host handles the
        // close. Keep each question paired with its own completion.
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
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
            if !matches!(kind, Prompt::Security) {
                prompting(kind, id);
                if !window.is_invalid() {
                    let _ = ShowWindow(window, SW_SHOW);
                    let _ = SetForegroundWindow(window);
                }
            } else if !window.is_invalid() {
                let _ = SetWindowSubclass(window, Some(owner_message), id, 0);
                let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
            }
            Self(window, id)
        }
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        prompting(Prompt::Ended, self.1);
        if !self.0.is_invalid() {
            unsafe {
                let _ = DestroyWindow(self.0);
            }
        }
    }
}

/// A user declining a Windows question ends this handoff quietly. Callers
/// that need to know whether a program actually started keep the Result.
pub fn handled(result: Result<()>) -> bool {
    match result {
        Ok(()) => true,
        Err(e) => e.code() == windows::Win32::Foundation::ERROR_CANCELLED.to_hresult(),
    }
}

#[test]
fn second_cancelled_prompt_needs_no_failure_notice() {
    use windows::Win32::Foundation::{ERROR_CANCELLED, ERROR_FILE_NOT_FOUND};
    assert!(handled(Ok(())));
    assert!(!handled(Err(ERROR_FILE_NOT_FOUND.to_hresult().into())));
    assert!(handled(Err(ERROR_CANCELLED.to_hresult().into())));
}

pub fn open(path: &str, args: &str, cwd: &str, admin: bool) -> Result<()> {
    // A file type handled by an in-process extension belongs in Explorer,
    // even when the caller reached us through a shortcut or Search.
    if args.is_empty() && !admin {
        if let Some((exe, words)) = crate::listing::opens_outside(path.as_ref()) {
            return open(&exe, &words, cwd, false);
        }
    }
    let file = HSTRING::from(path);
    execute(
        SHELLEXECUTEINFOW {
            lpFile: PCWSTR(file.as_ptr()),
            ..Default::default()
        },
        args,
        cwd,
        admin,
    )
}
/// Open exactly the item the user chose. With only lpFile, Windows may
/// append an executable extension even when the given folder exists.
pub fn open_item(path: &str) -> Result<()> {
    if let Some((exe, words)) = crate::listing::opens_outside(path.as_ref()) {
        return open(&exe, &words, "", false);
    }
    with_item(path, |item| execute(item, "", "", false)).or_else(|e| {
        if e.code() != windows::Win32::Foundation::ERROR_NO_ASSOCIATION.to_hresult() {
            return Err(e);
        }
        // SEE_MASK_FLAG_NO_UI can suppress the chooser along with error boxes.
        let owner = Owner::new(Prompt::Security);
        let path = HSTRING::from(path);
        let info = OPENASINFO {
            pcszFile: PCWSTR(path.as_ptr()),
            oaifInFlags: OAIF_EXEC,
            ..Default::default()
        };
        unsafe { SHOpenWithDialog(Some(owner.0), &info) }
    })
}
fn with_item(path: &str, run: impl FnOnce(SHELLEXECUTEINFOW) -> Result<()>) -> Result<()> {
    let mut id = std::ptr::null_mut();
    unsafe { SHParseDisplayName(&HSTRING::from(path), None, &mut id, 0, None)? };
    if id.is_null() {
        return Err(windows::Win32::Foundation::E_FAIL.into());
    }
    let result = run(SHELLEXECUTEINFOW {
        fMask: SEE_MASK_IDLIST,
        lpIDList: id.cast(),
        ..Default::default()
    });
    unsafe { ILFree(Some(id)) };
    result
}
fn execute(item: SHELLEXECUTEINFOW, args: &str, cwd: &str, admin: bool) -> Result<()> {
    let (parameters, directory) = (HSTRING::from(args), HSTRING::from(cwd));
    let owner = Owner::new(if admin {
        Prompt::Administrator
    } else {
        Prompt::Security
    });
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // Suppress shell error boxes. Windows still performs its security checks.
        fMask: item.fMask | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        hwnd: owner.0,
        lpVerb: if admin { w!("runas") } else { w!("open") },
        lpParameters: PCWSTR(parameters.as_ptr()),
        lpDirectory: if cwd.is_empty() {
            PCWSTR::null()
        } else {
            PCWSTR(directory.as_ptr())
        },
        nShow: SW_SHOWNORMAL.0,
        ..item
    };
    unsafe { ShellExecuteExW(&mut info) }
}

#[test]
fn second_folder_and_program_have_distinct_shell_items() {
    let _com = crate::Apartment::enter();
    let root = std::env::temp_dir().join(crate::agents::unique().unwrap());
    assert!(crate::files::allowed(&root));
    std::fs::create_dir(&root).unwrap();
    let folder = root.join("app");
    let other = root.join("app.exe");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(&other, b"test").unwrap();
    let mut selected = None;
    with_item(folder.to_str().unwrap(), |item| {
        let mut name = [0u16; 260];
        if item.lpFile.is_null()
            && item.fMask & SEE_MASK_IDLIST != 0
            && !item.lpIDList.is_null()
            && unsafe { SHGetPathFromIDListW(item.lpIDList.cast(), &mut name) }.as_bool()
        {
            selected = Some(String::from_utf16_lossy(
                &name[..name.iter().position(|v| *v == 0).unwrap()],
            ));
        }
        Ok(())
    })
    .unwrap();
    std::fs::remove_file(other).unwrap();
    std::fs::remove_dir(&folder).unwrap();
    std::fs::remove_dir(root).unwrap();
    assert_eq!(selected.as_deref(), folder.to_str());
}
