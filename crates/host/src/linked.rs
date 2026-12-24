//! What `build.rs` asks of the linker, held against the program it made.
//!
//! Sable lives in a folder its person can write to, and one short run of it
//! is an administrator. Its libraries come from the folder of Windows alone,
//! so that nothing put beside it gets into that run.
use std::{
    fs,
    path::Path,
    process::{Command, Stdio},
};
use windows::Win32::{
    Foundation::HWND,
    System::Diagnostics::Debug::{SetErrorMode, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX},
    UI::WindowsAndMessaging::HWND_MESSAGE,
};

/// Where a 64-bit program keeps its flags for the libraries it depends on.
fn load_flags(exe: &[u8]) -> usize {
    let word = |at: usize| u16::from_le_bytes([exe[at], exe[at + 1]]) as usize;
    let long = |at: usize| word(at) | word(at + 2) << 16;
    let pe = long(0x3c);
    let optional = pe + 24;
    assert_eq!(word(optional), 0x20b, "a 64-bit program");
    // The tenth directory is the one for loading.
    let directory = long(optional + 112 + 10 * 8);
    let sections = optional + word(pe + 20);
    let at = (0..word(pe + 6))
        .map(|n| sections + n * 40)
        .find_map(|s| {
            let into = directory.checked_sub(long(s + 12))?;
            (into < long(s + 8)).then(|| long(s + 20) + into)
        })
        .expect("a load directory");
    at + 0x4e
}
/// Whether the program still starts with something else under the names of
/// Windows' libraries beside it.
fn starts(exe: &Path) -> bool {
    Command::new(exe)
        .args(["--list", "no test has this name"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}
#[test]
fn nothing_beside_the_program_is_loaded_into_it() {
    let dir = std::env::temp_dir().join(format!("sable-linked-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let mut exe = fs::read(std::env::current_exe().unwrap()).unwrap();
    let flags = load_flags(&exe);
    let set = [exe[flags], exe[flags + 1]];
    let program = dir.join("program.exe");
    fs::write(&program, &exe).unwrap();
    for library in [
        "version.dll",
        "dwmapi.dll",
        "winhttp.dll",
        "VCRUNTIME140.dll",
    ] {
        fs::write(dir.join(library), "no library").unwrap()
    }
    // The copy that fails must not say so on somebody's screen.
    let before = unsafe { SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX) };
    let held = starts(&program);
    // Without the flag the very same files are taken, so they are the test.
    exe[flags] = 0;
    exe[flags + 1] = 0;
    fs::write(&program, &exe).unwrap();
    let open = starts(&program);
    unsafe { SetErrorMode(before) };
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(set, [0, 8], "/DEPENDENTLOADFLAG:0x800");
    assert!(held && !open, "with the flag {held}, without {open}");
}
/// The browser of Settings is a program of its own, and its libraries are not
/// in the folder of Windows. Takes a few seconds and shows nothing.
#[test]
#[ignore]
fn the_browser_still_starts() {
    use std::sync::mpsc::channel;
    use webview2_com::{self as wv, Microsoft::Web::WebView2::Win32::*};
    use windows::core::{w, HSTRING, PCWSTR};
    let _com = crate::events::Apartment::enter();
    let dir = std::env::temp_dir().join(format!("sable-browser-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let folder = HSTRING::from(dir.as_os_str());
    unsafe {
        let (tx, rx) = channel();
        let ready = wv::CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
            move |hr, environment| {
                let _ = tx.send(hr.map(|()| environment));
                Ok(())
            },
        ));
        CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &folder, None, &ready).unwrap();
        let environment = wv::wait_with_pump(rx).unwrap().unwrap().unwrap();
        let (tx, rx) = channel();
        let ready = wv::CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
            move |hr, controller| {
                let _ = tx.send(hr.map(|()| controller));
                Ok(())
            },
        ));
        let nowhere: HWND = HWND_MESSAGE;
        environment
            .CreateCoreWebView2Controller(nowhere, &ready)
            .unwrap();
        let controller = wv::wait_with_pump(rx).unwrap().unwrap().unwrap();
        let (tx, rx) = channel();
        let told = wv::ExecuteScriptCompletedHandler::create(Box::new(move |hr, answer| {
            let _ = tx.send(hr.map(|()| answer));
            Ok(())
        }));
        let page = controller.CoreWebView2().unwrap();
        page.ExecuteScript(w!("6*7"), &told).unwrap();
        let answer = wv::wait_with_pump(rx).unwrap().unwrap();
        controller.Close().unwrap();
        assert_eq!(answer, "42");
    }
    // The browser lets go of its folder a moment after it was closed.
    for _ in 0..50 {
        if fs::remove_dir_all(&dir).is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100))
    }
}
