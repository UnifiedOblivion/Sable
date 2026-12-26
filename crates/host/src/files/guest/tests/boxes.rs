//! When a program crashes Windows can put a box in front of whoever uses the
//! PC, wherever that program has its own windows, and it stays there until
//! somebody answers it. Nobody gets to see one about the processes that other
//! makers' code runs in, and none about a test.
//!
//! None of these tests can show one, not even when it fails: whatever is to
//! crash looks first whether it may, and says so where it may not.
use super::{super::end, super::pictures::Maker, *};
use std::{
    panic::{catch_unwind, resume_unwind, AssertUnwindSafe},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Mutex,
    },
};
use windows::{
    core::{w, BOOL},
    Win32::{
        System::{Diagnostics::Debug::*, JobObjects::*},
        UI::WindowsAndMessaging::*,
    },
};

/// Runs in every program of these tests before anything else does. The guest
/// is left out: it sees to that itself, and that is what is looked at here.
#[used]
#[link_section = ".CRT$XCU"]
static FIRST: extern "C" fn() = {
    extern "C" fn first() {
        let last = std::env::args().next_back().unwrap_or_default();
        if !last.starts_with(r"\\.\pipe\") {
            let _ = end::quiet();
        }
    }
    first
};

/// How the title of a box about this program begins.
fn title() -> String {
    let me = std::env::current_exe().unwrap();
    format!("{} - ", me.file_name().unwrap().display())
}
/// Those that stand on the display or on the desktop of these tests.
fn boxes() -> Vec<String> {
    unsafe extern "system" fn one(hwnd: HWND, all: LPARAM) -> BOOL {
        let mut title = [0; 300];
        let n = GetWindowTextW(hwnd, &mut title) as usize;
        (*(all.0 as *mut Vec<String>)).push(String::from_utf16_lossy(&title[..n]));
        true.into()
    }
    let mut all = Vec::<String>::new();
    let to = LPARAM(&raw mut all as isize);
    unsafe {
        let _ = EnumWindows(Some(one), to);
        let (name, how) = (HSTRING::from(DESK), DESKTOP_CONTROL_FLAGS(0));
        let rights = DESKTOP_ENUMERATE.0 | DESKTOP_READOBJECTS.0;
        if let Ok(desk) = OpenDesktopW(&name, how, false, rights) {
            let _ = EnumDesktopWindows(Some(desk), Some(one), to);
            let _ = CloseDesktop(desk);
        }
    }
    let title = title();
    all.retain(|t| t.starts_with(&title));
    all
}
/// Do something, and say which boxes were there meanwhile.
fn boxes_during<T>(work: impl FnOnce() -> T) -> (T, Vec<String>) {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    // One that is there is found. This one is never shown.
    unsafe {
        let title = HSTRING::from(title() + "Application Error");
        let (more, how) = (WINDOW_EX_STYLE(0), WS_POPUP);
        let class = w!("Static");
        let made = CreateWindowExW(more, class, &title, how, 0, 0, 0, 0, None, None, None, None);
        let made = made.unwrap();
        let found = boxes();
        DestroyWindow(made).unwrap();
        assert_eq!(found.len(), 1);
    }
    let over = AtomicBool::new(false);
    std::thread::scope(|s| {
        let eye = s.spawn(|| {
            let mut seen = vec![];
            while !over.load(Relaxed) {
                seen.extend(boxes());
                std::thread::sleep(Duration::from_millis(5))
            }
            seen
        });
        let done = catch_unwind(AssertUnwindSafe(work));
        over.store(true, Relaxed);
        let seen = eye.join().unwrap();
        (done.unwrap_or_else(|e| resume_unwind(e)), seen)
    })
}
/// What our own extension wrote down: whether Windows would have shown one.
fn would_be_one(notes: &Path) -> bool {
    let notes = std::fs::read_to_string(notes).unwrap_or_default();
    notes.contains("a box")
}

#[test]
fn an_extension_that_crashes_shows_none_whatever_the_error_mode_is() {
    let s = Stage::new(&[GOOD, LOUD]);
    let ((_, seen), boxes) = boxes_during(|| s.ask(s.files(1)));
    assert_eq!(
        (seen.names(), seen.left()),
        (THREE.to_vec(), vec![&*name(LOUD)])
    );
    assert!(!would_be_one(&s.notes), "Windows would have shown one");
    assert!(boxes.is_empty(), "{boxes:?}")
}
#[test]
fn one_that_makes_pictures_shows_none_either() {
    let dir = std::env::temp_dir().join(format!("sable-guest-boxes-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (file, notes) = (dir.join(format!("0{TYPE}")), dir.join("notes"));
    std::fs::write(&file, "x").unwrap();
    let (_desk, _odd) = (Desk::new(), Odd::new(&[LOUD]).draws(LOUD));
    std::env::set_var("SABLE_ODD_MENU", &notes);
    let maker = Maker::new(&start_pictures(DESK)).unwrap();
    let (drawn, boxes) = boxes_during(|| maker.picture(&file, 96, &|| true).is_ok());
    let would = would_be_one(&notes);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!drawn, "it was not the extension that was asked");
    assert!(!would, "Windows would have shown one");
    assert!(boxes.is_empty(), "{boxes:?}")
}

const FALLS: &str = "SABLE_TEST_FALLS";
#[test]
#[ignore = "Started by the next one"]
fn one_that_falls() {
    if std::env::var_os(FALLS).is_none() {
        return;
    }
    let mut how = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    unsafe {
        let to = (&raw mut how).cast();
        let size = size_of_val(&how) as u32;
        QueryInformationJobObject(None, JobObjectExtendedLimitInformation, to, size, None).unwrap();
        let flags = how.BasicLimitInformation.LimitFlags;
        assert!(flags.contains(JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION));
        SetErrorMode(SEM_FAILCRITICALERRORS);
        std::ptr::null_mut::<u8>().add(8).write_volatile(1)
    }
}
#[test]
fn a_test_that_crashes_shows_none() {
    let me = "files::guest::tests::boxes::one_that_falls";
    let (ended, boxes) = boxes_during(|| {
        Command::new(std::env::current_exe().unwrap())
            .args([me, "--exact", "--ignored"])
            .env(FALLS, "1")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap()
    });
    assert_eq!(ended.code(), Some(STATUS_ACCESS_VIOLATION.0), "it fell");
    assert!(boxes.is_empty(), "{boxes:?}")
}
