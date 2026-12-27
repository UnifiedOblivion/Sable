//! What Sable does for a copy that Sable Setup installed. A copy run from
//! anywhere else finds no entry of its own and changes nothing.
use std::path::Path;
use windows::{
    core::{w, PCWSTR},
    Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
    Win32::System::Registry::*,
};

/// The entry Sable Setup leaves among Windows' installed apps. Its name is
/// the AppId in `scripts/installer.iss`, which never changes.
const ENTRY: PCWSTR = w!(
    r"Software\Microsoft\Windows\CurrentVersion\Uninstall\{6F2B6C1E-5D0B-4E53-9C6A-7E7D0C8B4A21}_is1"
);
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// An in-app update replaces the executable and nothing else, so Windows
/// would go on listing the version Setup installed. Give the entry this
/// copy's version, when the entry is for this copy's folder.
pub fn refresh_version() {
    let Some(folder) = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf))
    else {
        return;
    };
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            ENTRY,
            None,
            KEY_QUERY_VALUE | KEY_SET_VALUE,
            &mut key,
        )
        .is_err()
        {
            return;
        }
        let read = |name: PCWSTR| {
            let mut buf = [0u16; 520];
            let mut len = 1040;
            RegGetValueW(
                key,
                None,
                name,
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut len),
            )
            .is_ok()
            .then(|| {
                String::from_utf16_lossy(
                    &buf[..buf.iter().position(|b| *b == 0).unwrap_or(buf.len())],
                )
            })
        };
        let ours = read(w!("InstallLocation")).is_some_and(|at| {
            at.trim_end_matches('\\')
                .eq_ignore_ascii_case(&folder.to_string_lossy())
        });
        if ours && read(w!("DisplayVersion")).as_deref() != Some(VERSION) {
            let wide: Vec<u16> = VERSION.encode_utf16().chain([0]).collect();
            let bytes = std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * 2);
            let _ = RegSetValueExW(key, w!("DisplayVersion"), None, REG_SZ, Some(bytes));
        }
        let _ = RegCloseKey(key);
    }
}

/// Sable Setup put this copy where it is, and its uninstaller takes it away.
pub fn is_installed() -> bool {
    let exe = std::env::current_exe().unwrap_or_default();
    let mut at = [0u16; 520];
    let mut len = 1040;
    let known = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            ENTRY,
            w!("InstallLocation"),
            RRF_RT_REG_SZ,
            None,
            Some(at.as_mut_ptr().cast()),
            Some(&mut len),
        )
    };
    let end = at.iter().position(|u| *u == 0).unwrap_or(at.len());
    let at = String::from_utf16_lossy(&at[..end]);
    known.is_ok()
        && exe.parent().is_some_and(|folder| {
            let at = at.trim_end_matches('\\');
            at.eq_ignore_ascii_case(&folder.to_string_lossy())
        })
}

/// Where Windows keeps what a person starts at sign-in, and where it notes
/// the entries switched off in Task Manager. Sable Setup writes the same
/// value when its startup box is ticked, so the switch in Settings shows
/// that choice too. Running Setup again applies its box once more.
const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const APPROVED: PCWSTR =
    w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run");
const NAME: PCWSTR = w!("Sable");

/// This copy as the sign-in entry names it.
fn command() -> Option<String> {
    Some(format!("\"{}\"", std::env::current_exe().ok()?.display()))
}
/// Windows starts this copy of Sable at sign-in: the entry names it, and
/// Task Manager has not switched the entry off.
pub fn starts_at_sign_in() -> bool {
    let Some(ours) = command() else {
        return false;
    };
    unsafe {
        let mut buf = [0u16; 520];
        let mut len = 1040;
        let named = RegGetValueW(
            HKEY_CURRENT_USER,
            RUN,
            NAME,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        )
        .is_ok()
            && String::from_utf16_lossy(
                &buf[..buf.iter().position(|b| *b == 0).unwrap_or(buf.len())],
            )
            .trim()
            .eq_ignore_ascii_case(&ours);
        // An odd first byte is an entry switched off in Task Manager.
        let mut state = [0u8; 12];
        let mut len = 12;
        let off = RegGetValueW(
            HKEY_CURRENT_USER,
            APPROVED,
            NAME,
            RRF_RT_REG_BINARY,
            None,
            Some(state.as_mut_ptr().cast()),
            Some(&mut len),
        )
        .is_ok()
            && state[0] & 1 == 1;
        named && !off
    }
}
/// Start this copy at sign-in, or stop any copy of Sable starting there.
/// Turning it on also clears a switch-off left in Task Manager.
pub fn start_at_sign_in(on: bool) -> windows::core::Result<()> {
    let wide: Vec<u16> = command()
        .ok_or_else(windows::core::Error::from_thread)?
        .encode_utf16()
        .chain([0])
        .collect();
    unsafe {
        let mut key = HKEY::default();
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            RUN,
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
        .ok()?;
        let done = if on {
            let bytes = std::slice::from_raw_parts(wide.as_ptr().cast::<u8>(), wide.len() * 2);
            RegSetValueExW(key, NAME, None, REG_SZ, Some(bytes))
        } else {
            match RegDeleteValueW(key, NAME) {
                ERROR_FILE_NOT_FOUND => ERROR_SUCCESS,
                other => other,
            }
        };
        let _ = RegCloseKey(key);
        done.ok()?;
        if on {
            let mut approved = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                APPROVED,
                None,
                KEY_SET_VALUE,
                &mut approved,
            )
            .is_ok()
            {
                let _ = RegDeleteValueW(approved, NAME);
                let _ = RegCloseKey(approved);
            }
        }
    }
    Ok(())
}

/// Take Sable's entries out of every tool's hook file that calls this
/// copy. Sable Setup runs this before it removes the program, so no tool is
/// left calling one that is gone. Hooks that call another copy of Sable,
/// and a file with the owner's own edits, are left as they are.
pub fn remove_agent_hooks() {
    use platform_win::{agents::hooks, preferences::AgentHarness};
    // This copy may never have started since it replaced an older one.
    for &harness in AgentHarness::ALL {
        let _ = hooks::upgrade(harness);
    }
    for harness in hooks::verified() {
        let _ = hooks::configure(harness, false);
    }
}
