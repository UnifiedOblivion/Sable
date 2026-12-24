//! The processes that take folders and give them back, as real programs in a
//! folder of the test's own. Each writes below `Software\SableTest`, in a key
//! that this test makes and removes. The PC's own classes are never written.
use platform_win::folders::registry::{read, Node, TEST_ROOT};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use windows::{
    core::HSTRING,
    Win32::{Foundation::*, System::Registry::*, UI::WindowsAndMessaging::*},
};

const DONE: i32 = 0;
const REFUSED: i32 = 2;
const TAKEN: i32 = 5;

/// Waits until it is told to end, as a Sable that runs.
#[test]
#[ignore = "Started by the other tests here"]
fn a_sable_that_runs() {
    let Ok(way) = std::env::var("SABLE_TEST_RUNS") else {
        return;
    };
    let pipe = (way == "answers").then(|| {
        let folder = std::env::current_exe().unwrap();
        let name = platform_win::pipe::name("open", folder.parent().unwrap());
        let end = platform_win::pipe::End::new().unwrap();
        platform_win::pipe::Server::new(&name, end).unwrap()
    });
    let _ = std::io::stdin().read(&mut [0]);
    drop(pipe);
}

/// A PC with one key and one folder.
struct Pc {
    name: String,
    folder: PathBuf,
}
impl Pc {
    fn new() -> Self {
        let id = windows::core::GUID::new().unwrap().to_u128();
        let name = format!("{id:032x}");
        let folder = std::env::temp_dir().join(format!("sable-take-{name}"));
        fs::create_dir(&folder).unwrap();
        let pc = Self { name, folder };
        pc.sable("Sable");
        pc
    }
    /// A copy of Sable in a folder of this name, with one that seems to run.
    fn sable(&self, folder: &str) -> PathBuf {
        let folder = self.folder.join(folder);
        fs::create_dir(&folder).unwrap();
        let me = std::env::current_exe().unwrap();
        for (from, to) in [
            (Path::new(env!("CARGO_BIN_EXE_sable")), "sable.exe"),
            (&me, "sable.previous-test.exe"),
        ] {
            let to = folder.join(to);
            if fs::hard_link(from, &to).is_err() {
                fs::copy(from, &to).unwrap();
            }
        }
        folder.join("sable.exe")
    }
    fn exe(&self) -> PathBuf {
        self.folder.join(r"Sable\sable.exe")
    }
    fn at(&self, key: &str) -> String {
        format!(r"Software\SableTest\{}\{key}", self.name)
    }
    fn read(&self, key: &str) -> Option<Node> {
        read(HKEY_CURRENT_USER, &self.at(key))
    }
    fn classes(&self) -> Node {
        self.read("Classes").unwrap_or_default()
    }
    fn set(&self, key: &str, name: &str, text: &str) {
        let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let (data, size) = (Some(wide.as_ptr().cast()), wide.len() as u32 * 2);
        let (key, name) = (HSTRING::from(self.at(key)), HSTRING::from(name));
        let set = unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, &name, REG_SZ.0, data, size) };
        set.ok().unwrap()
    }
    /// A file manager that has folders, and whose program is there.
    fn rival(&self) -> PathBuf {
        let exe = self.folder.join("rival.exe");
        fs::write(&exe, "").unwrap();
        let line = format!("\"{}\" \"%1\"", exe.display());
        for class in ["Directory", "Drive"] {
            let shell = format!(r"Classes\{class}\shell");
            self.set(&format!(r"{shell}\open\command"), "", &line);
            self.set(&shell, "", "open");
        }
        exe
    }
    fn command(&self, sable: &Path, args: &[&str]) -> Command {
        let mut command = Command::new(sable);
        command.args(args).env(TEST_ROOT, &self.name);
        command
    }
    fn run(&self, sable: &Path, args: &[&str]) -> i32 {
        let ended = self.command(sable, args).status().unwrap();
        ended.code().unwrap()
    }
    fn runs(&self, way: &str) -> Child {
        let folder = self.exe();
        Command::new(folder.with_file_name("sable.previous-test.exe"))
            .args(["a_sable_that_runs", "--exact", "--ignored"])
            .env("SABLE_TEST_RUNS", way)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap()
    }
    /// The program that a double click on a folder starts, by its line.
    fn opens(&self) -> Option<String> {
        self.read(r"Classes\Directory\shell\open\command")?.text("")
    }
    fn has_way_back(&self) -> bool {
        self.exe().with_file_name("Give folders back.reg").exists()
    }
}
impl Drop for Pc {
    fn drop(&mut self) {
        let key = HSTRING::from(format!(r"Software\SableTest\{}", self.name));
        unsafe {
            let _ = RegDeleteTreeW(HKEY_CURRENT_USER, &key);
            // The last one takes the key above along.
            let top = windows::core::w!(r"Software\SableTest");
            let _ = RegDeleteKeyW(HKEY_CURRENT_USER, top);
        }
        // A program that has just ended can be held for a moment longer.
        for _ in 0..50 {
            if fs::remove_dir_all(&self.folder).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100))
        }
    }
}
/// Until something is so, for so many seconds at the most.
fn within(seconds: u64, so: impl Fn() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < end {
        if so() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20))
    }
    so()
}

#[test]
fn folders_are_taken_and_given_back_by_the_program_itself() {
    let pc = Pc::new();
    pc.rival();
    let (before, sable) = (pc.classes(), pc.exe());
    let from = Instant::now();
    assert_eq!(pc.run(&sable, &["--take-folders"]), DONE);
    println!(
        "taken in {:?}, with the start of the program",
        from.elapsed()
    );
    let line = format!("\"{}\" --open \"%1\"", sable.display());
    assert_eq!(pc.opens(), Some(line));
    let shell = pc.read(r"Classes\Directory\shell").unwrap();
    assert_eq!(shell.text("").as_deref(), Some("open"));
    // Files cannot show these two yet.
    for id in [
        "{20D04FE0-3AEA-1069-A2D8-08002B30309D}",
        "{645FF040-5081-101B-9F08-00AA002F954E}",
    ] {
        assert!(pc.read(&format!(r"Classes\CLSID\{id}")).is_none());
    }
    assert!(pc.has_way_back());
    let held = pc.classes();
    // A second time changes nothing, nor does a look at the next start.
    assert_eq!(pc.run(&sable, &["--take-folders"]), DONE);
    assert_eq!(pc.run(&sable, &["--take-folders", "again"]), DONE);
    assert_eq!(pc.classes(), held);
    assert_eq!(pc.run(&sable, &["--give-back"]), DONE);
    assert_eq!(pc.classes(), before);
    assert!(pc.read("Sable").is_none() && !pc.has_way_back());
    // There is nothing to give back now, and that is no fault.
    assert_eq!(pc.run(&sable, &["--give-back"]), DONE);
    assert_eq!(pc.classes(), before);
}
/// A debug build that is given no key of a test's own has the real classes
/// before it. It writes nothing there, whatever it is asked.
#[test]
fn a_build_for_tests_never_writes_the_real_classes() {
    let pc = Pc::new();
    let sable = pc.exe();
    for args in [
        &["--take-folders"][..],
        &["--take-folders", "again"],
        &["--give-back"],
        &["--give-back", "for-now"],
    ] {
        for root in [None, Some(r"..\Classes"), Some("")] {
            let mut command = pc.command(&sable, args);
            match root {
                Some(root) => command.env(TEST_ROOT, root),
                None => command.env_remove(TEST_ROOT),
            };
            let code = command.status().unwrap().code();
            assert_eq!(code, Some(REFUSED), "{args:?} {root:?}");
        }
    }
    assert!(!pc.has_way_back());
}
/// The Sable that had folders was moved, deleted, or is a second one.
#[test]
fn a_sable_goes_on_for_one_that_is_gone_and_leaves_one_that_is_there() {
    let pc = Pc::new();
    let rival = pc.rival();
    let (before, first) = (pc.classes(), pc.exe());
    let second = pc.sable("Second");
    assert_eq!(pc.run(&first, &["--take-folders"]), DONE);
    let held = pc.classes();
    // Neither its start nor its uninstaller touches the first one's.
    assert_eq!(pc.run(&second, &["--take-folders", "again"]), DONE);
    assert_eq!(pc.run(&second, &["--give-back"]), DONE);
    assert_eq!(pc.run(&second, &["--give-back", "for-now"]), DONE);
    assert_eq!(pc.classes(), held);
    // The first one is gone, and nobody gave anything back.
    fs::remove_file(&first).unwrap();
    assert_eq!(pc.run(&second, &["--take-folders", "again"]), DONE);
    let line = format!("\"{}\" --open \"%1\"", second.display());
    assert_eq!(pc.opens(), Some(line));
    // With what was there before the first one.
    assert_eq!(pc.run(&second, &["--give-back"]), DONE);
    assert_eq!(pc.classes(), before);
    // The rival is removed while Sable has folders: Windows answers again.
    assert_eq!(pc.run(&second, &["--take-folders"]), DONE);
    fs::remove_file(rival).unwrap();
    assert_eq!(pc.run(&second, &["--give-back"]), DONE);
    assert_eq!(pc.classes(), Node::default());
}
/// Somebody else takes folders while a portable Sable is closed.
#[test]
fn a_newer_program_keeps_what_it_took() {
    let pc = Pc::new();
    let sable = pc.exe();
    assert_eq!(pc.run(&sable, &["--take-folders"]), DONE);
    assert_eq!(pc.run(&sable, &["--give-back", "for-now"]), DONE);
    assert_eq!(pc.opens(), None);
    pc.rival();
    let theirs = pc.classes();
    assert_eq!(pc.run(&sable, &["--take-folders", "again"]), TAKEN);
    assert_eq!(pc.classes(), theirs);
    // Asked for by hand it takes them, and they go back to the newer one.
    assert_eq!(pc.run(&sable, &["--take-folders"]), DONE);
    assert_eq!(pc.run(&sable, &["--give-back"]), DONE);
    assert_eq!(pc.classes(), theirs);
}

/// The hidden window of a process, for what Windows says to windows.
fn window_of(process: u32) -> Option<HWND> {
    let class = windows::core::w!("SableHoldsFolders");
    let mut last = None;
    while let Ok(h) = unsafe { FindWindowExW(None, last, class, None) } {
        let mut owner = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut owner)) };
        if owner == process {
            return Some(h);
        }
        last = Some(h)
    }
    None
}
/// A portable copy gives folders back however it ends, and when the session
/// does. It is the copy itself that may be gone after that.
#[test]
fn a_portable_copy_gives_folders_back_when_it_ends() {
    let pc = Pc::new();
    pc.rival();
    let (before, sable) = (pc.classes(), pc.exe());
    assert_eq!(pc.run(&sable, &["--take-folders"]), DONE);
    let held = pc.classes();
    let holder = |process: u32| {
        let args = ["--hold-folders", &process.to_string()];
        pc.command(&sable, &args).spawn().unwrap()
    };
    // An update: the next Sable answers soon after the last one has ended.
    let mut runs = pc.runs("waits");
    let mut holds = holder(runs.id());
    assert!(within(5, || window_of(holds.id()).is_some()));
    assert_eq!(pc.classes(), held);
    runs.kill().unwrap();
    runs.wait().unwrap();
    let mut next = pc.runs("answers");
    assert!(holds.wait().unwrap().success());
    assert_eq!(pc.classes(), held);
    // It is ended from outside, and none comes after it.
    let mut holds = holder(next.id());
    assert!(within(5, || window_of(holds.id()).is_some()));
    next.kill().unwrap();
    next.wait().unwrap();
    let from = Instant::now();
    assert!(holds.wait().unwrap().success());
    println!(
        "given back {:?} after a portable copy was ended",
        from.elapsed()
    );
    assert_eq!(pc.classes(), before);
    // The next start has them again.
    assert_eq!(pc.run(&sable, &["--take-folders", "again"]), DONE);
    assert_eq!(pc.classes(), held);
    // The session ends while it runs.
    let mut runs = pc.runs("waits");
    let mut holds = holder(runs.id());
    assert!(within(5, || window_of(holds.id()).is_some()));
    let window = window_of(holds.id()).unwrap();
    let from = Instant::now();
    unsafe {
        let asked = SendMessageW(window, WM_QUERYENDSESSION, None, None);
        assert_eq!(asked, LRESULT(1), "it holds up the end of the session");
        SendMessageW(window, WM_ENDSESSION, Some(WPARAM(1)), None);
    }
    println!(
        "given back in {:?} at the end of the session",
        from.elapsed()
    );
    assert_eq!(pc.classes(), before);
    assert!(holds.wait().unwrap().success());
    drop(runs.stdin.take());
    runs.wait().unwrap();
}
