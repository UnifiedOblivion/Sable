//! A guest in which something hangs, once Files has gone. Nobody would find
//! it: it has no window, and nothing waits for it any more.
use super::{super::role::LOST, *};
use std::{
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    process::{Child, Command, Stdio},
};
use windows::Win32::{
    Storage::FileSystem::FILE_FLAG_OVERLAPPED,
    System::{Ioctl::FSCTL_REQUEST_BATCH_OPLOCK, Threading::*, IO::*},
};

/// A file whose holder is asked before anybody else opens it, and does not
/// answer: whoever tries waits, as for a library on a drive that has gone.
struct Mute {
    _file: File,
    asked: OwnedHandle,
    _state: Box<OVERLAPPED>,
}
impl Mute {
    fn new(path: &Path) -> Self {
        let mut how = File::options();
        how.read(true).custom_flags(FILE_FLAG_OVERLAPPED.0);
        let file = how.open(path).unwrap();
        unsafe {
            let bell = CreateEventW(None, true, false, None).unwrap();
            let mut state = Box::new(OVERLAPPED {
                hEvent: bell,
                ..Default::default()
            });
            let of = HANDLE(file.as_raw_handle());
            let code = FSCTL_REQUEST_BATCH_OPLOCK;
            let told = DeviceIoControl(of, code, None, 0, None, 0, None, Some(&mut *state));
            assert_eq!(told.unwrap_err().code(), ERROR_IO_PENDING.to_hresult());
            Self {
                _file: file,
                asked: OwnedHandle::from_raw_handle(bell.0),
                _state: state,
            }
        }
    }
    /// Until somebody waits for it.
    fn holds_somebody(&self) {
        let bell = HANDLE(self.asked.as_raw_handle());
        let came = unsafe { WaitForSingleObject(bell, 20_000) };
        assert_eq!(came, WAIT_OBJECT_0, "nobody has looked at it")
    }
}
/// The one of ours whose library nobody can open.
fn away(library: &Path) {
    std::fs::write(library, "x").unwrap();
    let id = known::braces(class(AWAY));
    let server = format!(r"CLSID\{id}\InprocServer32");
    set(&format!(r"CLSID\{id}"), "", &name(AWAY));
    set(&server, "", &library.to_string_lossy());
    let at = format!(r"{PROGID}\shellex\ContextMenuHandlers\odd{AWAY}");
    set(&at, "", &id)
}
fn gone(guest: u32, within: Duration) {
    let from = Instant::now();
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, guest) else {
            return;
        };
        let end = WaitForSingleObject(process, within.as_millis() as u32);
        let _ = CloseHandle(process);
        println!("gone after {:?}", from.elapsed());
        assert_eq!(end, WAIT_OBJECT_0, "the guest is still there")
    }
}
/// Longer than anything it may still have open.
fn at_last() -> Duration {
    LOST + Duration::from_secs(4)
}
/// The one guest that was started since.
fn guest_of(files: u32, before: &[u32]) -> u32 {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        let one = running_of(files).into_iter().find(|p| !before.contains(p));
        if let Some(one) = one {
            return one;
        }
        assert!(Instant::now() < until, "no guest was started");
        std::thread::sleep(Duration::from_millis(5))
    }
}

/// Files as a process of its own, which somebody else ends. It asks for a
/// menu, closes that again and goes on.
#[test]
#[ignore = "Started by the other tests here"]
fn files_itself() {
    let Some(dir) = std::env::var_os("SABLE_GUEST_FILES").map(PathBuf::from) else {
        return;
    };
    if dir.join("picture").exists() {
        let maker = super::super::pictures::Maker::new(&start_pictures(DESK)).unwrap();
        std::fs::write(dir.join("asked"), "x").unwrap();
        let _ = maker.picture(&dir.join(format!("0{TYPE}")), 64, &|| true);
        return;
    }
    let (guest, _heard) = guest(None);
    let on = Target::Items {
        folder: dir.clone(),
        names: vec![format!("0{TYPE}").into()],
        folders: 0,
    };
    let number = guest.ask(on, 16);
    std::fs::write(dir.join("asked"), "x").unwrap();
    while !dir.join("closed").exists() {
        std::thread::sleep(Duration::from_millis(5))
    }
    guest.forget(number);
    std::fs::write(dir.join("done"), "x").unwrap();
    std::thread::sleep(Duration::from_secs(60))
}
/// Ends it as a fault would.
struct Files(Child);
impl Files {
    fn start(dir: &Path) -> Self {
        let me = "files::guest::tests::stays::files_itself";
        let mut files = Command::new(std::env::current_exe().unwrap());
        files.args([me, "--exact", "--ignored"]);
        files.env("SABLE_GUEST_FILES", dir).stdout(Stdio::null());
        Self(files.spawn().unwrap())
    }
    fn wait_for(&self, file: &Path) {
        let until = Instant::now() + Duration::from_secs(20);
        while !file.exists() {
            assert!(Instant::now() < until, "Files did not go on");
            std::thread::sleep(Duration::from_millis(5))
        }
    }
    fn close_the_menu(&self, dir: &Path) {
        std::fs::write(dir.join("closed"), "x").unwrap();
        self.wait_for(&dir.join("done"));
        // The guest has that word now.
        std::thread::sleep(Duration::from_millis(300))
    }
    fn end(mut self) {
        self.0.kill().unwrap();
        self.0.wait().unwrap();
    }
}

/// The library of one of them does not open. Whoever finds out who is to be
/// asked waits for it, and must not hold up the one that listens.
#[test]
fn a_library_that_does_not_open_keeps_no_guest() {
    let s = Stage::new(&[GOOD]);
    let library = s.dir.join("away.dll");
    away(&library);
    let mute = Mute::new(&library);
    // It is told to go.
    let before = running();
    let number = s.guest.ask(s.files(1), 16);
    let guest = guest_of(std::process::id(), &before);
    mute.holds_somebody();
    s.guest.forget(number);
    s.guest.leave();
    // Nothing of a person's is open in it, so nobody waits that long.
    gone(guest, Duration::from_secs(3));
    drop(mute);
    // Nobody is left to tell it.
    let mute = Mute::new(&library);
    let files = Files::start(&s.dir);
    let guest = guest_of(files.0.id(), &[]);
    mute.holds_somebody();
    files.close_the_menu(&s.dir);
    files.end();
    gone(guest, Duration::from_secs(3))
}
/// It says of nobody that they are asked. The menu does not wait for ever,
/// says so, and the next guest is asked again.
#[test]
fn a_guest_that_says_nothing_is_given_up() {
    let s = Stage::new(&[GOOD]);
    let library = s.dir.join("away.dll");
    away(&library);
    let mute = Mute::new(&library);
    let (number, seen) = s.ask(s.files(1));
    assert_eq!(seen.left(), [files::menu::words::REST]);
    assert!(seen.all < Duration::from_secs(14), "{:?}", seen.all);
    drop(mute);
    s.guest.forgive(seen.left[0].0);
    // Its library is no library, so there is nothing of that one.
    assert_eq!(s.rest_of(number, Instant::now()).names(), THREE)
}
/// One of them never comes back while Windows loads it. No other library can
/// be loaded in that process from then on, and no thread begins.
#[test]
fn one_that_hangs_inside_windows_loader_keeps_no_guest() {
    let s = Stage::new(&[GOOD, COMMAND]);
    std::env::set_var("SABLE_ODD_MENU_HANGS", "1");
    let files = Files::start(&s.dir);
    std::env::remove_var("SABLE_ODD_MENU_HANGS");
    let guest = guest_of(files.0.id(), &[]);
    // It loads them before anybody asks.
    files.wait_for(&s.dir.join("asked"));
    s.noted();
    files.close_the_menu(&s.dir);
    files.end();
    gone(guest, at_last())
}
/// The same for the process that makes pictures: whoever knows the type hangs
/// in it, and Files ends without a word.
#[test]
fn a_picture_that_hangs_keeps_no_process() {
    let _desk = Desk::new();
    let _odd = Odd::new(&[]).draws(HANGS_WHEN_ASKED);
    let dir = std::env::temp_dir().join(format!("sable-guest-maker-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join(format!("0{TYPE}")), "x").unwrap();
    std::fs::write(dir.join("picture"), "x").unwrap();
    let files = Files::start(&dir);
    let maker = guest_of(files.0.id(), &[]);
    files.wait_for(&dir.join("asked"));
    std::thread::sleep(Duration::from_millis(700));
    files.end();
    gone(maker, Duration::from_secs(3));
    std::fs::remove_dir_all(&dir).unwrap()
}
/// Something that was chosen hangs, and shows nothing.
#[test]
fn something_chosen_that_hangs_keeps_it_for_a_while_only() {
    let s = Stage::new(&[HANGS_WHEN_CHOSEN]);
    let before = running();
    let (number, seen) = s.ask(s.files(1));
    let guest = guest_of(std::process::id(), &before);
    s.guest.act(number, seen.theirs[0].id, (0, 0));
    s.guest.leave();
    gone(guest, at_last())
}
