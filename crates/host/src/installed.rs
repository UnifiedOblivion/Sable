//! What Sable does for a copy that Sable Setup installed. A copy run from
//! anywhere else finds no entry of its own and changes nothing.
use std::path::Path;
use windows::{
    core::{w, PCWSTR},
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

/// Take Sable's entries out of every tool's hook file that calls this
/// copy. Sable Setup runs this before it removes the program, so no tool is
/// left calling one that is gone. Hooks that call another copy of Sable,
/// and a file with the owner's own edits, are left as they are.
pub fn remove_agent_hooks() {
    use platform_win::agents::hooks;
    for harness in hooks::verified() {
        let _ = hooks::configure(harness, false);
    }
}
