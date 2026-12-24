//! `sable.exe --files` and the process it starts for other makers' code, both
//! as real programs, on a desktop that is not shown and with settings of the
//! test's own.
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use windows::{
    core::{w, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        System::{
            Diagnostics::ToolHelp::*, ProcessStatus::*, StationsAndDesktops::*, Threading::*,
        },
        UI::WindowsAndMessaging::*,
    },
};

struct Stage {
    desk: HDESK,
    files: PROCESS_INFORMATION,
    dir: PathBuf,
}
impl Stage {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("sable-real-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        for name in ["a.txt", "b.png"] {
            std::fs::write(dir.join(name), "x").unwrap()
        }
        std::env::set_var("LOCALAPPDATA", dir.join("data"));
        let rights = [
            DESKTOP_CREATEWINDOW,
            DESKTOP_CREATEMENU,
            DESKTOP_ENUMERATE,
            DESKTOP_HOOKCONTROL,
            DESKTOP_READOBJECTS,
            DESKTOP_WRITEOBJECTS,
        ];
        let rights = rights.iter().fold(0, |all, r| all | r.0);
        let program = env!("CARGO_BIN_EXE_sable");
        let line = format!("\"{program}\" --files \"{}\"", dir.display());
        let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
        let mut name: Vec<u16> = "SableRealGuest\0".encode_utf16().collect();
        unsafe {
            let of = PCWSTR(name.as_ptr());
            let flags = DESKTOP_CONTROL_FLAGS(0);
            let desk = CreateDesktopW(of, PCWSTR::null(), None, flags, rights, None).unwrap();
            SetThreadDesktop(desk).unwrap();
            let how = STARTUPINFOW {
                cb: size_of::<STARTUPINFOW>() as u32,
                lpDesktop: PWSTR(name.as_mut_ptr()),
                ..Default::default()
            };
            let mut files = PROCESS_INFORMATION::default();
            CreateProcessW(
                &HSTRING::from(program),
                Some(PWSTR(line.as_mut_ptr())),
                None,
                None,
                false,
                PROCESS_CREATION_FLAGS(0),
                None,
                None,
                &how,
                &mut files,
            )
            .unwrap();
            Self { desk, files, dir }
        }
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        unsafe {
            // It would linger for a minute, for the next window.
            let _ = TerminateProcess(self.files.hProcess, 0);
            WaitForSingleObject(self.files.hProcess, 5000);
            let _ = CloseHandle(self.files.hProcess);
            let _ = CloseHandle(self.files.hThread);
            let _ = CloseDesktop(self.desk);
        }
        std::thread::sleep(Duration::from_millis(200));
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
/// What a process has started that is still there.
fn children(of: u32) -> Vec<u32> {
    let mut out = vec![];
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).unwrap();
        let mut one = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = Process32FirstW(all, &mut one);
        while more.is_ok() {
            if one.th32ParentProcessID == of {
                out.push(one.th32ProcessID)
            }
            more = Process32NextW(all, &mut one)
        }
        let _ = CloseHandle(all);
    }
    out
}
fn wait<T>(what: &str, seconds: u64, mut is: impl FnMut() -> Option<T>) -> T {
    let until = Instant::now() + Duration::from_secs(seconds);
    loop {
        if let Some(it) = is() {
            return it;
        }
        assert!(Instant::now() < until, "{what}");
        std::thread::sleep(Duration::from_millis(20))
    }
}
/// What a process holds for itself, in MiB.
fn holds(process: u32) -> f64 {
    let mut all = PROCESS_MEMORY_COUNTERS_EX::default();
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).unwrap();
        let size = size_of_val(&all) as u32;
        GetProcessMemoryInfo(process, (&raw mut all).cast(), size).unwrap();
        let _ = CloseHandle(process);
    }
    all.PrivateUsage as f64 / 1048576.
}
fn is_shown(hwnd: HWND) -> bool {
    unsafe { IsWindowVisible(hwnd) }.as_bool()
}
fn post(hwnd: HWND, msg: u32, (x, y): (i32, i32)) {
    let at = LPARAM((y as u16 as isize) << 16 | x as u16 as isize);
    unsafe { PostMessageW(Some(hwnd), msg, WPARAM(0), at) }.unwrap()
}

/// The guest comes with the first window, answers its menu, and goes with
/// the last one.
#[test]
fn the_guest_lives_as_long_as_there_is_a_window() {
    let stage = Stage::new();
    let find = |class| unsafe { FindWindowW(class, None) }.ok();
    let shown = |class| find(class).filter(|h| is_shown(*h));
    let window = wait("no window came", 20, || shown(w!("Sable.Files")));
    let pid = stage.files.dwProcessId;
    let guest = wait("no guest came", 10, || children(pid).pop());
    // Longer than it takes to get ready for the first menu.
    std::thread::sleep(Duration::from_millis(2500));
    let (files, ready) = (holds(pid), holds(guest));
    let mut size = RECT::default();
    unsafe { GetClientRect(window, &mut size) }.unwrap();
    // The empty space of the list is near its lower right corner.
    let at = (size.right - 60, size.bottom - 60);
    post(window, WM_RBUTTONDOWN, at);
    post(window, WM_RBUTTONUP, at);
    let menu = wait("no menu came", 5, || shown(w!("Sable.Files.Menu")));
    std::thread::sleep(Duration::from_millis(500));
    println!(
        "Files holds {files:.1} MiB, {:.1} with a menu. The guest {ready:.1} ready, {:.1} after",
        holds(pid),
        holds(guest)
    );
    assert_eq!(children(pid), [guest], "it did not live through the menu");
    unsafe {
        let escape = WPARAM(0x1b);
        PostMessageW(Some(menu), WM_KEYDOWN, escape, LPARAM(1)).unwrap()
    }
    wait("the menu stays", 5, || (!is_shown(menu)).then_some(()));
    post(window, WM_CLOSE, (0, 0));
    wait("the guest stays", 8, || {
        children(pid).is_empty().then_some(())
    });
    let kept: &Path = &stage.dir.join("data");
    assert!(kept.exists(), "the settings of this PC were used")
}
