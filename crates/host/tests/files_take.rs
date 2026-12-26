//! The processes that take folders and give them back, as real programs in a
//! folder of the test's own. Each writes below `Software\SableTest`, in a key
//! that this test makes and removes. The PC's own classes are never written.
//! Only a debug build can be given such a key. Any other one would take the
//! folders of this PC, so there these tests are not there.
#![cfg(debug_assertions)]
use platform_win::folders::registry::{read, Node, TEST_ROOT};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
use windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::{
        Foundation::*,
        Security::{Authorization::*, DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR},
        System::{Registry::*, StationsAndDesktops::*, Threading::*},
        UI::WindowsAndMessaging::*,
    },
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
    // One that has no window and copies files. It leaves when it is asked to.
    if let Some(name) = way.strip_prefix("leaves ") {
        let asked = leaving(name);
        std::process::exit(match unsafe { WaitForSingleObject(asked, 60_000) } {
            WAIT_OBJECT_0 => 0,
            _ => 1,
        })
    }
    let pipe = (way == "answers").then(|| {
        let folder = std::env::current_exe().unwrap();
        let name = platform_win::pipe::name("open", folder.parent().unwrap());
        let end = platform_win::pipe::End::new().unwrap();
        platform_win::pipe::Server::new(&name, end).unwrap()
    });
    let _ = std::io::stdin().read(&mut [0]);
    drop(pipe);
}

/// How a copy of this program stands in for a `sable.exe` that is broken.
const STANDS_IN: &str = "SABLE_TEST_STANDS_IN";
/// It has to come before anybody reads what the program was started with, so
/// Windows' own start of a program calls it.
#[used]
#[link_section = ".CRT$XCU"]
static BEFORE_ANYTHING: extern "C" fn() = stands_in;
extern "C" fn stands_in() {
    let exe = std::env::current_exe().unwrap_or_default();
    let Ok(way) = std::env::var(STANDS_IN) else {
        return;
    };
    // Everything that Setup starts is given the same.
    if !exe.ends_with("sable.exe") {
        return;
    }
    if way == "crashes" {
        // As Windows ends one, but without a report of it.
        unsafe { TerminateProcess(GetCurrentProcess(), 0xc000_0005) }.unwrap()
    }
    // With a window of this class that never answers, or without any.
    if let Some(class) = way.strip_prefix("hangs as ") {
        let class = HSTRING::from(class);
        unsafe {
            let made = WNDCLASSW {
                lpfnWndProc: Some(answers),
                lpszClassName: PCWSTR(class.as_ptr()),
                ..Default::default()
            };
            RegisterClassW(&made);
            let (quiet, style) = (WS_EX_NOACTIVATE, WS_POPUP);
            CreateWindowExW(
                quiet, &class, None, style, 0, 0, 1, 1, None, None, None, None,
            )
            .unwrap();
        }
        fs::write(exe.with_file_name("hangs"), "").unwrap()
    }
    std::thread::sleep(Duration::from_secs(80));
    std::process::exit(1)
}
unsafe extern "system" fn answers(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    DefWindowProcW(h, msg, w, l)
}

/// What Setup sets while everybody should leave: `files/leaving.rs`.
fn leaving(name: &str) -> HANDLE {
    let name = format!(r"Local\Software-SableTest-{name}-Sable-is-leaving");
    unsafe { CreateEventW(None, true, false, &HSTRING::from(name)) }.unwrap()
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
        let runs = folder.join("sable.previous-test.exe");
        if fs::hard_link(&me, &runs).is_err() {
            fs::copy(me, runs).unwrap();
        }
        let exe = folder.join("sable.exe");
        self.put_sable(&exe);
        exe
    }
    /// A file of its own, as every copy of Sable is one.
    fn put_sable(&self, exe: &Path) {
        let _ = fs::remove_file(exe);
        fs::copy(env!("CARGO_BIN_EXE_sable"), exe).unwrap();
    }
    /// A key of this PC's is gone, by whoever it was.
    fn loses(&self, key: &str) {
        let gone = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(self.at(key))) };
        gone.ok().unwrap()
    }
    /// Whether a double click starts a Sable, whichever it is.
    fn asks_a_sable(&self) -> bool {
        format!("{:?}", self.texts("Classes")).contains("sable.exe")
    }
    fn texts(&self, key: &str) -> Vec<String> {
        fn all(node: &Node, to: &mut Vec<String>) {
            to.extend(node.values.iter().filter_map(|v| node.text(&v.0)));
            node.keys.iter().for_each(|(_, key)| all(key, to))
        }
        let mut to = vec![];
        all(&self.read(key).unwrap_or_default(), &mut to);
        to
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
fn within(seconds: u64, mut so: impl FnMut() -> bool) -> bool {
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
    // This PC and the bin, by names that `--open` reads.
    for (id, name) in [
        ("{20D04FE0-3AEA-1069-A2D8-08002B30309D}", "MyComputerFolder"),
        ("{645FF040-5081-101B-9F08-00AA002F954E}", "RecycleBinFolder"),
    ] {
        let at = format!(r"Classes\CLSID\{id}\shell\open\command");
        let line = format!("\"{}\" --open \"shell:{name}\"", sable.display());
        assert_eq!(pc.read(&at).and_then(|node| node.text("")), Some(line));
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
/// Two copies of Sable on one PC. Nobody has asked the second one.
#[test]
fn a_sable_takes_only_what_it_was_asked_to() {
    let pc = Pc::new();
    let rival = pc.rival();
    let (before, first) = (pc.classes(), pc.exe());
    let second = pc.sable("Second");
    let ends = |sable: &Path, args: &[&str]| assert_eq!(pc.run(sable, args), DONE, "{args:?}");
    ends(&first, &["--take-folders"]);
    let held = pc.classes();
    // Neither its start nor its uninstaller touches the first one's.
    ends(&second, &["--take-folders", "again"]);
    ends(&second, &["--give-back"]);
    ends(&second, &["--give-back", "for-now"]);
    assert_eq!(pc.classes(), held);
    // The first one is closed and deleted. Folders open fine by then, and
    // what it wanted is forgotten.
    ends(&first, &["--give-back", "for-now"]);
    fs::remove_file(&first).unwrap();
    ends(&second, &["--take-folders", "again"]);
    assert_eq!(pc.classes(), before);
    assert!(pc.read("Sable").is_none());
    // It is deleted, and nobody gave anything back. No folder opens until
    // another Sable starts, and that one only puts it right.
    pc.put_sable(&first);
    ends(&first, &["--take-folders"]);
    fs::remove_file(&first).unwrap();
    ends(&second, &["--take-folders", "again"]);
    assert_eq!(pc.classes(), before);
    assert!(pc.read("Sable").is_none());
    // Asked to, it takes them.
    ends(&second, &["--take-folders"]);
    let line = format!("\"{}\" --open \"%1\"", second.display());
    assert_eq!(pc.opens(), Some(line));
    ends(&second, &["--give-back"]);
    assert_eq!(pc.classes(), before);
    // The rival is removed while Sable has folders: Windows answers again.
    ends(&second, &["--take-folders"]);
    fs::remove_file(rival).unwrap();
    // Nothing but the empty keys that the rival had made.
    ends(&second, &["--give-back"]);
    assert_eq!(pc.texts("Classes"), [""; 0]);
}
/// The folder of a portable copy is moved while it is closed, or after it was
/// ended with nobody there to give folders back.
#[test]
fn a_sable_that_was_moved_goes_on_where_it_is() {
    let pc = Pc::new();
    pc.rival();
    let (before, mut sable) = (pc.classes(), pc.exe());
    assert_eq!(pc.run(&sable, &["--take-folders"]), DONE);
    for (rests, to) in [(true, "Moved"), (false, "Moved once more")] {
        if rests {
            assert_eq!(pc.run(&sable, &["--give-back", "for-now"]), DONE);
        }
        let folder = pc.folder.join(to);
        fs::rename(sable.parent().unwrap(), &folder).unwrap();
        sable = folder.join("sable.exe");
        assert_eq!(pc.run(&sable, &["--take-folders", "again"]), DONE);
        let line = format!("\"{}\" --open \"%1\"", sable.display());
        assert_eq!(pc.opens(), Some(line), "{to}");
    }
    assert_eq!(pc.run(&sable, &["--give-back"]), DONE);
    assert_eq!(pc.classes(), before);
}
/// Sable was started through a junction and takes folders. Its uninstaller
/// knows the plain path, and it is the same program.
#[test]
fn a_sable_is_known_by_every_path_to_it() {
    let pc = Pc::new();
    pc.rival();
    let (before, sable) = (pc.classes(), pc.exe());
    let junction = pc.folder.join("Other way");
    let made = Command::new("cmd")
        .args(["/d", "/c", "mklink", "/J"])
        .args([&junction, sable.parent().unwrap()])
        .stdout(Stdio::null())
        .status();
    assert!(made.unwrap().success());
    let other = junction.join("sable.exe");
    let ends: [&[&str]; 2] = [&["--give-back"], &["--give-back", "for-now"]];
    for args in ends {
        assert_eq!(pc.run(&other, &["--take-folders"]), DONE);
        assert!(pc.opens().is_some_and(|line| line.contains("Other way")));
        assert_eq!(pc.run(&sable, args), DONE);
        assert_eq!(pc.classes(), before, "{args:?}");
    }
    // It goes by itself, and nothing behind it.
    fs::remove_dir(&junction).unwrap();
}
/// A cleaner removes `HKCU\Software\Sable`, the note, and leaves the verbs.
#[test]
fn a_sable_that_has_lost_its_note_leaves_no_verb_behind() {
    let pc = Pc::new();
    let sable = pc.exe();
    let loses = |args: &[&[&str]]| {
        pc.rival();
        assert_eq!(pc.run(&sable, &["--take-folders"]), DONE);
        pc.loses("Sable");
        for args in args {
            assert_eq!(pc.run(&sable, args), DONE, "{args:?}");
        }
        assert!(!pc.asks_a_sable(), "{args:?}: {:?}", pc.texts("Classes"));
        assert!(pc.read("Sable\\Before").is_none(), "{args:?}");
        assert!(!pc.has_way_back(), "{args:?}");
    };
    let (rest, again) = (["--give-back", "for-now"], ["--take-folders", "again"]);
    // It is closed, or started, or asked to give them back.
    loses(&[&rest]);
    loses(&[&again]);
    loses(&[&["--give-back"]]);
    // Settings say "off" then, and somebody turns it on.
    loses(&[&["--take-folders"], &rest]);
    loses(&[&["--take-folders"], &rest, &again, &["--give-back"]]);
    // The copy that lost it is gone as well, and another one starts.
    let second = pc.sable("Second");
    pc.rival();
    assert_eq!(pc.run(&sable, &["--take-folders"]), DONE);
    pc.loses("Sable");
    fs::remove_file(&sable).unwrap();
    assert_eq!(pc.run(&second, &again), DONE);
    assert!(!pc.asks_a_sable());
}
/// An older Sable had taken folders and drives, and this one takes Win+E too.
#[test]
fn a_later_sable_takes_what_the_older_one_did_not_know() {
    let pc = Pc::new();
    pc.rival();
    let win_e = r"Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}";
    pc.set(
        &format!(r"{win_e}\shell\opennewwindow\command"),
        "",
        "rival",
    );
    let (before, sable) = (pc.classes(), pc.exe());
    assert_eq!(pc.run(&sable, &["--take-folders"]), DONE);
    let held = pc.classes();
    // As that one would have left it.
    let slot = pc.read(r"Sable\Before").unwrap();
    let slot = slot
        .keys
        .iter()
        .find(|(_, key)| key.text("At").is_some_and(|at| at.contains("52205fd8")));
    pc.loses(&format!(r"Sable\Before\{}", slot.unwrap().0));
    pc.loses(win_e);
    pc.set(
        &format!(r"{win_e}\shell\opennewwindow\command"),
        "",
        "rival",
    );
    assert_ne!(pc.classes(), held);
    assert_eq!(pc.run(&sable, &["--take-folders", "again"]), DONE);
    assert_eq!(pc.classes(), held);
    assert_eq!(pc.run(&sable, &["--give-back"]), DONE);
    // `rival` is no program that Windows finds, so it gets nothing back.
    assert_eq!(pc.texts(win_e), [""; 0]);
    assert_eq!(pc.classes().key("Directory"), before.key("Directory"));
}
/// One is enough for one Sable, however often folders are turned on.
#[test]
fn one_process_watches_over_one_sable() {
    let pc = Pc::new();
    let sable = pc.exe();
    assert_eq!(pc.run(&sable, &["--take-folders"]), DONE);
    let mut runs = pc.runs("waits");
    let args = ["--hold-folders", &runs.id().to_string()];
    let mut first = pc.command(&sable, &args).spawn().unwrap();
    assert!(within(5, || window_of(first.id()).is_some()));
    let mut second = pc.command(&sable, &args).spawn().unwrap();
    let ended = within(3, || second.try_wait().unwrap().is_some());
    let first_ended = first.try_wait().unwrap().is_some();
    drop(runs.stdin.take());
    runs.wait().unwrap();
    for one in [&mut first, &mut second] {
        assert!(one.wait().unwrap().success());
    }
    assert!(ended && !first_ended);
    assert!(!pc.asks_a_sable());
}
/// The process that takes folders goes on when the Sable that wanted them is
/// closed meanwhile. The one that watches was there before it.
#[test]
fn a_sable_closed_while_it_takes_folders_gives_them_back() {
    let pc = Pc::new();
    pc.rival();
    let (before, sable) = (pc.classes(), pc.exe());
    let mut runs = pc.runs("waits");
    let args = ["--hold-folders", &runs.id().to_string()];
    let mut holds = pc.command(&sable, &args).spawn().unwrap();
    assert!(within(5, || window_of(holds.id()).is_some()));
    runs.kill().unwrap();
    runs.wait().unwrap();
    assert_eq!(pc.run(&sable, &["--take-folders"]), DONE);
    assert_ne!(pc.classes(), before);
    assert!(holds.wait().unwrap().success());
    assert_eq!(pc.classes(), before);
}
/// Nobody comes after the one that watches, so it does not leave at the first
/// key that something else on the PC has for a moment.
#[test]
fn folders_go_back_once_windows_lets_them() {
    let pc = Pc::new();
    pc.rival();
    let (before, sable) = (pc.classes(), pc.exe());
    assert_eq!(pc.run(&sable, &["--take-folders"]), DONE);
    let mut runs = pc.runs("waits");
    let args = ["--hold-folders", &runs.id().to_string()];
    let mut holds = pc.command(&sable, &args).spawn().unwrap();
    assert!(within(5, || window_of(holds.id()).is_some()));
    let keys = [r"open\command", "open"];
    let keys = keys.map(|key| pc.at(&format!(r"Classes\Directory\shell\{key}")));
    keys.iter().for_each(|k| protect(k, w!("D:P(A;;KR;;;WD)")));
    runs.kill().unwrap();
    runs.wait().unwrap();
    // It has tried by the time that it says it is on its way.
    let tried = within(12, || {
        let note = pc.read(r"Sable\Before").unwrap_or_default();
        note.values.iter().any(|value| value.0 == "Leaving")
    });
    std::thread::sleep(Duration::from_millis(300));
    let waits = holds.try_wait().unwrap().is_none();
    let refused = pc.asks_a_sable();
    keys.iter().for_each(|k| protect(k, w!("D:P(A;;KA;;;WD)")));
    let good = holds.wait().unwrap().success();
    assert!(tried && waits && refused && good);
    assert_eq!(pc.classes(), before);
    // The next start has them again.
    assert_eq!(pc.run(&sable, &["--take-folders", "again"]), DONE);
    assert!(pc.asks_a_sable());
    assert_eq!(pc.run(&sable, &["--give-back"]), DONE);
}
/// Setup 0.8.0 knows nothing of folders, and what it installs ends with
/// "Usage" when it is asked for one. It asks every window of Sable's to close,
/// waits until no Sable runs, and puts its own program there.
#[test]
fn an_older_sable_never_finds_folders_with_this_one() {
    let pc = Pc::new();
    pc.rival();
    let (before, sable) = (pc.classes(), pc.exe());
    // Without the process that watches, as it was for installed copies.
    for watched in [false, true] {
        assert_eq!(pc.run(&sable, &["--take-folders"]), DONE);
        let mut runs = pc.runs("waits");
        let mut holds = watched.then(|| {
            let args = ["--hold-folders", &runs.id().to_string()];
            pc.command(&sable, &args).spawn().unwrap()
        });
        if let Some(holds) = &mut holds {
            let id = holds.id();
            assert!(within(5, || window_of(id).is_some()));
            // Its `taskkill /IM sable.exe`, for this one alone.
            let kill = Path::new(r"C:\Windows\System32\taskkill.exe");
            let args = ["/PID", &id.to_string()];
            let asked = Command::new(kill).args(args).stdout(Stdio::null()).status();
            assert!(asked.unwrap().success());
            assert!(within(6, || holds.try_wait().unwrap().is_some()));
        }
        runs.kill().unwrap();
        runs.wait().unwrap();
        fs::write(&sable, "0.8.0").unwrap();
        assert_eq!(pc.asks_a_sable(), !watched, "{:?}", pc.texts("Classes"));
        pc.put_sable(&sable);
    }
    assert_eq!(pc.classes(), before);
}
/// Somebody else takes folders while a portable Sable is closed.
#[test]
fn a_newer_program_keeps_what_it_took() {
    let pc = Pc::new();
    let sable = pc.exe();
    assert_eq!(pc.run(&sable, &["--take-folders"]), DONE);
    assert_eq!(pc.run(&sable, &["--give-back", "for-now"]), DONE);
    assert_eq!(pc.opens(), None);
    // Run now, this file would take folders from whoever comes.
    assert!(!pc.has_way_back());
    pc.rival();
    let win_e = r"Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow";
    let line = format!("\"{}\"", pc.folder.join("rival.exe").display());
    pc.set(&format!(r"{win_e}\command"), "", &line);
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
    // Setup asks everybody to leave.
    assert_eq!(pc.run(&sable, &["--take-folders", "again"]), DONE);
    let mut holds = holder(runs.id());
    assert!(within(5, || window_of(holds.id()).is_some()));
    let asked = leaving(&pc.name);
    unsafe { SetEvent(asked) }.unwrap();
    assert!(holds.wait().unwrap().success());
    assert_eq!(pc.classes(), before);
    unsafe { CloseHandle(asked) }.unwrap();
    drop(runs.stdin.take());
    runs.wait().unwrap();
}

/// A Setup with the code that `installer.iss` has for folders and for closing
/// Sable. It does one step of that and ends before it would install anything.
struct Setup(PathBuf);
impl Setup {
    /// `since` is the first version that is asked to give folders back.
    fn new(pc: &Pc, name: &str, since: &str) -> Self {
        let (folder, key) = (pc.folder.display(), &pc.name);
        let code = concat!(env!("CARGO_MANIFEST_DIR"), r"\..\..\scripts\folders.iss");
        let script = pc.folder.join(format!("{name}.iss"));
        let text = format!(
            r#"#define Under "SableTest\{key}\"
#define SableFolder "{folder}\Sable"
#define SableImage "sable-holds.exe"
#define WayBack "{folder}\Sable\Give folders back.reg"
#define GivesBackSince "{since}"
#define Patience "3000"
[Setup]
AppName=Sable test
AppVersion=1
DefaultDirName={folder}\nowhere
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
Uninstallable=no
OutputBaseFilename={name}
#include "{code}"
[Code]
function InitializeSetup: Boolean;
var
  Step: String;
  Good: Boolean;
begin
  Step := ExpandConstant('{{param:step}}');
  if Step = 'close' then
    Good := CloseSable
  else if Step = 'give' then
    Good := GiveFoldersBack
  else
    Good := LendFoldersBack;
  if Good then
    Log('Result: good')
  else
    Log('Result: bad');
  Result := False;
end;
"#
        );
        fs::write(&script, text).unwrap();
        let programs = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap());
        let made = Command::new(programs.join(r"Programs\Inno Setup 6\ISCC.exe"))
            .arg("/Qp")
            .arg(format!("/O{folder}"))
            .arg(script)
            .status();
        assert!(made.unwrap().success());
        Self(pc.folder.join(format!("{name}.exe")))
    }
    /// Whether the step went well, by the log of Setup.
    fn does(&self, pc: &Pc, step: &str) -> bool {
        self.does_with(pc, step, "")
    }
    /// The same where `sable.exe` is a stand-in that does this.
    fn does_with(&self, pc: &Pc, step: &str, way: &str) -> bool {
        let log = pc.folder.join("setup.log");
        let _ = fs::remove_file(&log);
        let from = Instant::now();
        let line = format!(
            "\"{}\" /VERYSILENT /SUPPRESSMSGBOXES /SP- /step={step} \"/LOG={}\"",
            self.0.display(),
            log.display()
        );
        let runs = Apart::start(&line, &pc.name, way);
        assert!(runs.ends_within(60), "Setup did not end: {step} {way}");
        let said = fs::read_to_string(log).unwrap();
        println!("-- {step}, {:?}", from.elapsed());
        for line in said.lines() {
            let line = line.get(26..).unwrap_or_default();
            if line.starts_with("Folders:") || line.starts_with("Result:") {
                println!("   {line}")
            }
        }
        assert!(said.contains("Result: "), "{said}");
        said.contains("Result: good")
    }
}
/// A program on a desktop of its own, so that nothing it shows is ever in
/// front of anybody. It is ended when this is dropped. Those of one test are
/// on one desktop.
struct Apart(HANDLE, HDESK);
impl Apart {
    fn start(line: &str, root: &str, way: &str) -> Self {
        let own = [(TEST_ROOT, root), (STANDS_IN, way)];
        let own = own.map(|(name, value)| (name.to_string(), value.to_string()));
        let mut around: Vec<u16> = std::env::vars()
            .filter(|(name, _)| own.iter().all(|one| one.0 != *name))
            .chain(own.iter().filter(|one| !one.1.is_empty()).cloned())
            .flat_map(|(name, value)| {
                format!("{name}={value}\0")
                    .encode_utf16()
                    .collect::<Vec<_>>()
            })
            .collect();
        around.push(0);
        let name = HSTRING::from(format!("SableTest-{root}"));
        let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
        let mut place = name.to_vec();
        place.push(0);
        unsafe {
            let all = GENERIC_ALL.0;
            let own =
                CreateDesktopW(&name, None, None, DESKTOP_CONTROL_FLAGS(0), all, None).unwrap();
            let mut made = PROCESS_INFORMATION::default();
            let start = STARTUPINFOW {
                cb: size_of::<STARTUPINFOW>() as u32,
                lpDesktop: windows::core::PWSTR(place.as_mut_ptr()),
                ..Default::default()
            };
            CreateProcessW(
                None,
                Some(windows::core::PWSTR(line.as_mut_ptr())),
                None,
                None,
                false,
                CREATE_UNICODE_ENVIRONMENT,
                Some(around.as_ptr().cast()),
                None,
                &start,
                &mut made,
            )
            .unwrap();
            let _ = CloseHandle(made.hThread);
            Self(made.hProcess, own)
        }
    }
    fn ends_within(&self, seconds: u32) -> bool {
        unsafe { WaitForSingleObject(self.0, seconds * 1000) == WAIT_OBJECT_0 }
    }
}
impl Drop for Apart {
    fn drop(&mut self) {
        unsafe {
            let _ = TerminateProcess(self.0, 1);
            WaitForSingleObject(self.0, 5000);
            let _ = CloseHandle(self.0);
            let _ = CloseDesktop(self.1);
        }
    }
}
/// Who may do what with a key, in Windows' own short form.
fn protect(key: &str, rights: PCWSTR) {
    unsafe {
        let mut who = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(rights, 1, &mut who, None).unwrap();
        let mut at = HKEY::default();
        let access = REG_SAM_FLAGS(windows::Win32::Storage::FileSystem::WRITE_DAC.0);
        let open = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            None,
            access,
            &mut at,
        );
        open.ok().unwrap();
        let set = RegSetKeySecurity(at, DACL_SECURITY_INFORMATION, who);
        let _ = RegCloseKey(at);
        let _ = LocalFree(Some(HLOCAL(who.0)));
        set.ok().unwrap()
    }
}
/// What the uninstaller and an update by Setup do before they touch the
/// program: the very code of `scripts/folders.iss`, in Setup itself.
#[test]
#[ignore = "Needs Inno Setup 6. Installs nothing"]
fn setup_gives_folders_back() {
    let pc = Pc::new();
    pc.rival();
    let (before, sable) = (pc.classes(), pc.exe());
    // No other test's program is this file, as it is with a second name.
    let own = |from: &Path| {
        let _ = fs::remove_file(&sable);
        fs::copy(from, &sable).unwrap();
    };
    own(Path::new(env!("CARGO_BIN_EXE_sable")));
    let setup = Setup::new(&pc, "setup", "0, 0, 1, 0");
    // Nothing runs, and folders are somebody else's.
    for step in ["close", "give", "lend"] {
        assert!(setup.does(&pc, step), "{step}");
        assert_eq!(pc.classes(), before);
    }
    // One without a window is asked to leave, and does.
    let worker = pc.folder.join(r"Sable\sable-holds.exe");
    fs::copy(std::env::current_exe().unwrap(), &worker).unwrap();
    let mut works = Command::new(&worker)
        .args(["a_sable_that_runs", "--exact", "--ignored"])
        .env("SABLE_TEST_RUNS", format!("leaves {}", pc.name))
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert!(works.try_wait().unwrap().is_none());
    assert!(setup.does(&pc, "close"));
    assert!(works.wait().unwrap().success());
    // One that does not is found out by the program it keeps in use.
    let mut runs = pc.runs("waits");
    let mut busy = Command::new(&sable)
        .args(["--hold-folders", &runs.id().to_string()])
        .env(TEST_ROOT, "nobody-asks-here")
        .spawn()
        .unwrap();
    assert!(within(5, || window_of(busy.id()).is_some()));
    assert!(!setup.does(&pc, "close"));
    busy.kill().unwrap();
    busy.wait().unwrap();
    drop(runs.stdin.take());
    runs.wait().unwrap();

    // An update by Setup, and the first start after it.
    let take = |args: &[&str]| assert_eq!(pc.run(&sable, args), DONE);
    take(&["--take-folders"]);
    let held = pc.classes();
    assert!(setup.does(&pc, "lend"));
    assert_eq!(pc.classes(), before);
    take(&["--take-folders", "again"]);
    assert_eq!(pc.classes(), held);
    // The uninstaller, with folders and with folders lent back.
    assert!(setup.does(&pc, "give"));
    assert_eq!(pc.classes(), before);
    assert!(pc.read("Sable").is_none() && !pc.has_way_back());
    take(&["--take-folders"]);
    assert!(setup.does(&pc, "lend") && setup.does(&pc, "give"));
    assert_eq!(pc.classes(), before);
    assert!(pc.read("Sable").is_none() && !pc.has_way_back());

    // The program is gone, or is none any more: File Explorer opens folders.
    let no_verb_of_ours = || pc.texts("Classes").is_empty();
    for broken in [false, true] {
        pc.rival();
        take(&["--take-folders"]);
        fs::remove_file(&sable).unwrap();
        if broken {
            fs::write(&sable, "Not a program").unwrap()
        }
        assert!(setup.does(&pc, "lend"), "Setup has to be able to repair it");
        assert_eq!(pc.classes(), held);
        assert!(setup.does(&pc, "give"));
        assert!(no_verb_of_ours(), "{:?}", pc.classes());
        assert!(pc.read("Sable").is_none() && !pc.has_way_back());
        own(Path::new(env!("CARGO_BIN_EXE_sable")));
    }
    // An older Sable has come back over the one that took folders. It is
    // never started for this, because it would open.
    let later = Setup::new(&pc, "later", "99, 0, 0, 0");
    pc.rival();
    take(&["--take-folders"]);
    assert!(later.does(&pc, "lend"));
    assert_eq!(pc.classes(), held);
    assert!(later.does(&pc, "give"));
    assert!(no_verb_of_ours());

    // Windows refuses. Then the uninstaller has to know that.
    pc.rival();
    take(&["--take-folders"]);
    let keys = [r"open\command", "open"];
    let keys = keys.map(|key| pc.at(&format!(r"Classes\Directory\shell\{key}")));
    keys.iter().for_each(|k| protect(k, w!("D:P(A;;KR;;;WD)")));
    let good = setup.does(&pc, "give");
    keys.iter().for_each(|k| protect(k, w!("D:P(A;;KA;;;WD)")));
    assert!(!good);
    // The next try, by "Retry" in its message, gives back all of it.
    assert!(setup.does(&pc, "give"));
    assert_eq!(pc.classes(), before);
    assert!(pc.read("Sable").is_none() && !pc.has_way_back());
}
/// What a running Sable starts when a verb of its own starts nothing any more.
/// The process looks for itself, for much can have happened since.
#[test]
fn only_a_verb_that_starts_nothing_is_mended() {
    let pc = Pc::new();
    let rival = pc.rival();
    let sable = pc.exe();
    let does = |args: &[&str]| assert_eq!(pc.run(&sable, args), DONE, "{args:?}");
    let mend = || does(&["--take-folders", "mend"]);
    let left_alone = |what: &str| {
        let before = pc.classes();
        mend();
        assert_eq!(pc.classes(), before, "{what}");
    };
    let command = r"Classes\Directory\shell\open\command";
    // The program from before is removed. It clears its command, not the verb.
    does(&["--take-folders"]);
    let held = pc.classes();
    left_alone("nothing is missing");
    pc.loses(command);
    mend();
    assert_eq!(pc.classes(), held);
    // The same while folders are given back until the next start.
    does(&["--give-back", "for-now"]);
    left_alone("the pause at quitting");
    pc.loses(command);
    left_alone("an uninstaller in that pause");
    assert!(!pc.asks_a_sable());
    // Another program has taken them since.
    pc.rival();
    does(&["--take-folders"]);
    let line = format!("\"{}\" \"%1\"", rival.display());
    pc.set(command, "", &line);
    left_alone("somebody else has them");
    // Another Sable has them, and that one looks after them itself.
    let other = pc.sable("Other");
    assert_eq!(pc.run(&other, &["--take-folders"]), DONE);
    pc.loses(command);
    left_alone("another Sable has them");
    does(&["--give-back"]);
    assert_eq!(pc.run(&other, &["--give-back"]), DONE);
    left_alone("nobody has asked for it");
}
/// The uninstaller asks Sable each time. That changes nothing where folders
/// are not its own.
#[test]
#[ignore = "Needs Inno Setup 6. Installs nothing"]
fn the_uninstaller_leaves_folders_of_others_alone() {
    let pc = Pc::new();
    let setup = Setup::new(&pc, "setup", "0, 0, 1, 0");
    let nobody = pc.classes();
    assert!(setup.does(&pc, "give"));
    assert_eq!(pc.classes(), nobody);
    pc.rival();
    let before = pc.classes();
    assert!(setup.does(&pc, "give"));
    assert_eq!(pc.classes(), before);
    // Another Sable has them, which stays on this PC.
    assert_eq!(pc.run(&pc.sable("Other"), &["--take-folders"]), DONE);
    let others = pc.classes();
    assert!(setup.does(&pc, "give"));
    assert_eq!(pc.classes(), others);
}
/// Sable was started through a junction and has folders by that path. Setup
/// knows it for the same one, also where `sable.exe` can say nothing any more.
#[test]
#[ignore = "Needs Inno Setup 6. Installs nothing"]
fn setup_sees_through_a_junction_without_sables_help() {
    let pc = Pc::new();
    pc.rival();
    let (before, sable) = (pc.classes(), pc.exe());
    let setup = Setup::new(&pc, "setup", "0, 0, 1, 0");
    let junction = pc.folder.join("Other way");
    let made = Command::new("cmd")
        .args(["/d", "/c", "mklink", "/J"])
        .arg(&junction)
        .arg(sable.parent().unwrap())
        .stdout(Stdio::null())
        .status();
    assert!(made.unwrap().success());
    let take = || {
        let way = junction.join("sable.exe");
        assert_eq!(pc.run(&way, &["--take-folders"]), DONE)
    };
    let mut wrong = vec![];
    take();
    if !setup.does(&pc, "lend") || pc.classes() != before {
        wrong.push("an update lends nothing")
    }
    for what in ["it is gone", "it is no program"] {
        pc.put_sable(&sable);
        pc.rival();
        take();
        fs::remove_file(&sable).unwrap();
        if what == "it is no program" {
            fs::write(&sable, "Not a program").unwrap()
        }
        let good = setup.does(&pc, "give");
        if !good || pc.asks_a_sable() || pc.read("Sable").is_some() {
            wrong.push(what)
        }
    }
    // Another Sable is another one, by whatever path.
    pc.put_sable(&sable);
    assert_eq!(pc.run(&sable, &["--give-back"]), DONE);
    assert_eq!(pc.run(&pc.sable("Other"), &["--take-folders"]), DONE);
    let others = pc.classes();
    fs::remove_file(&sable).unwrap();
    assert!(setup.does(&pc, "give"));
    assert_eq!(pc.classes(), others);
    fs::remove_dir(&junction).unwrap();
    assert!(wrong.is_empty(), "{wrong:?}");
}
/// Every folder is dead by then, and Setup is how a person repairs that.
#[test]
#[ignore = "Needs Inno Setup 6. Installs nothing"]
fn setup_goes_on_past_a_sable_that_does_not_run() {
    let pc = Pc::new();
    let (sable, me) = (pc.exe(), std::env::current_exe().unwrap());
    let setup = Setup::new(&pc, "setup", "0, 0, 1, 0");
    let mut wrong = vec![];
    for way in ["crashes", "hangs", "is for another processor"] {
        pc.rival();
        pc.put_sable(&sable);
        assert_eq!(pc.run(&sable, &["--take-folders"]), DONE);
        let mut program = fs::read(&me).unwrap();
        if way.starts_with("is") {
            let head = u32::from_le_bytes(program[0x3c..0x40].try_into().unwrap()) as usize;
            assert_eq!(program[head..head + 6], *b"PE\0\0\x64\x86");
            program[head + 4..head + 6].copy_from_slice(&0xaa64u16.to_le_bytes())
        }
        fs::write(&sable, program).unwrap();
        // The next program is put there, and starts with folders again.
        if !setup.does_with(&pc, "lend", way) {
            wrong.push(format!("an update stops where it {way}"))
        }
        if !setup.does_with(&pc, "give", way) {
            wrong.push(format!("the uninstaller stops where it {way}"))
        }
        assert_eq!(pc.texts("Classes"), [""; 0], "{way}");
        assert!(pc.read("Sable").is_none() && !pc.has_way_back());
        // And nothing that Setup has started is still there.
        assert!(within(5, || fs::remove_file(&sable).is_ok()), "{way}");
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
/// It does not close when it is asked to, however often.
#[test]
#[ignore = "Needs Inno Setup 6. Installs nothing"]
fn setup_ends_a_sable_that_hangs_and_none_that_works() {
    let pc = Pc::new();
    let sable = pc.exe();
    fs::remove_file(&sable).unwrap();
    fs::copy(std::env::current_exe().unwrap(), &sable).unwrap();
    let setup = Setup::new(&pc, "setup", "0, 0, 1, 0");
    let hangs = sable.with_file_name("hangs");
    let start = |class: &str| {
        let _ = fs::remove_file(&hangs);
        let line = format!("\"{}\"", sable.display());
        let runs = Apart::start(&line, &pc.name, &format!("hangs as {class}"));
        assert!(within(5, || hangs.exists()));
        runs
    };
    // One that copies files has windows of Windows' own at the most.
    let works = start("OleMainThreadWndClass");
    assert!(!setup.does(&pc, "close"), "it is there still");
    assert!(!works.ends_within(0), "it was in the middle of something");
    drop(works);
    let shell = start("Sable.Native");
    assert!(setup.does(&pc, "close"), "it can never be removed");
    assert!(shell.ends_within(0));
}

#[path = "proof_c/take.rs"]
mod proof_c;
