//! A desktop of its own for the tests that work windows. What runs there can
//! be seen by nobody, can take no focus from the user and reaches none of
//! their windows: a program sees only the desktop it was started on. So such
//! a test starts this program once more, over there, and waits for it.
use std::{
    io::{BufRead, BufReader, Read, Seek},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    process::{Child, Command, Stdio},
    sync::mpsc,
    time::Duration,
};
use windows::{
    core::{w, HSTRING, PCWSTR, PWSTR},
    Win32::{
        Foundation::*,
        System::{
            JobObjects::*, LibraryLoader::GetModuleHandleW, StationsAndDesktops::*, Threading::*,
        },
        UI::{Controls::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

/// Names the desktop in the program that runs there.
const HERE: &str = "SABLE_STAGE";
/// Says which window the program is to show.
const APP: &str = "SABLE_STAGE_APP";
const DESKTOP_ALL: u32 = 0x1000_0000;

/// The desktop this thread is on.
fn desktop() -> String {
    let mut name = [0u16; 128];
    let read = unsafe {
        GetThreadDesktop(GetCurrentThreadId()).and_then(|d| {
            GetUserObjectInformationW(
                HANDLE(d.0),
                UOI_NAME,
                Some(name.as_mut_ptr().cast()),
                size_of_val(&name) as u32,
                None,
            )
        })
    };
    let end = name.iter().position(|c| *c == 0).unwrap_or(0);
    read.map(|_| String::from_utf16_lossy(&name[..end]))
        .unwrap_or_default()
}
/// Whether this program runs on a desktop made for a test. Only then may a
/// test press, move or type.
pub fn here() -> bool {
    std::env::var(HERE).is_ok_and(|name| name.starts_with("sable-test-") && name == desktop())
}

/// What a browser is started with to be nobody's: a profile of its own, which
/// is made here, no sound, and no questions about a first start or about being
/// the usual one.
pub fn browser(file: &str, profile: &std::path::Path) -> Vec<String> {
    std::fs::create_dir_all(profile).unwrap();
    if !file.contains("firefox") {
        return [
            &format!("--user-data-dir={}", profile.display()),
            "--no-first-run",
            "--no-default-browser-check",
            "--mute-audio",
            "--disable-sync",
        ]
        .map(str::to_owned)
        .to_vec();
    }
    // Firefox takes the rest from a file of the profile.
    let prefs = [
        ("app.update.auto", "false"),
        ("app.update.background.enabled", "false"),
        ("browser.aboutwelcome.enabled", "false"),
        ("browser.preonboarding.enabled", "false"),
        ("browser.sessionstore.resume_from_crash", "false"),
        ("browser.shell.checkDefaultBrowser", "false"),
        ("browser.startup.homepage_override.mstone", "\"ignore\""),
        // Without this one a first start puts it among what starts with
        // Windows, by a trial that Mozilla turns on from outside.
        (
            "browser.startup.windowsLaunchOnLogin.alreadyApplied",
            "true",
        ),
        ("browser.startup.windowsLaunchOnLogin.enabled", "false"),
        ("datareporting.policy.dataSubmissionEnabled", "false"),
        ("media.volume_scale", "\"0.0\""),
        ("termsofuse.bypassNotification", "true"),
        ("toolkit.telemetry.reportingpolicy.firstRun", "false"),
    ];
    let line = |(name, to): (&str, &str)| format!("user_pref(\"{name}\", {to});\n");
    let all: String = prefs.into_iter().map(line).collect();
    std::fs::write(profile.join("user.js"), all).unwrap();
    vec!["-profile".into(), profile.display().to_string()]
}

/// Runs a test on a desktop of its own. `name` is its full path, as
/// `cargo test` prints it. Every program it starts ends with it.
pub fn run(name: &str, test: impl FnOnce()) {
    // Another test sets it for a moment while it starts its own program.
    let started = {
        let _one = ENV.lock().unwrap_or_else(|e| e.into_inner());
        std::env::var(HERE).is_ok()
    };
    if started {
        assert!(here(), "not on the desktop made for this test");
        // As the shell is, so that places are in real pixels.
        let _ = crate::dpi_aware();
        return test();
    }
    let place = format!("sable-test-{}", once());
    let mut said = tempfile();
    let code = unsafe {
        let desk = CreateDesktopW(
            &HSTRING::from(&place),
            None,
            None,
            DESKTOP_CONTROL_FLAGS(0),
            DESKTOP_ALL,
            None,
        )
        .expect("a desktop for the test");
        let job = OwnedHandle::from_raw_handle(CreateJobObjectW(None, None).unwrap().0);
        let mut limit = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limit.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            HANDLE(job.as_raw_handle()),
            JobObjectExtendedLimitInformation,
            (&raw const limit).cast(),
            size_of_val(&limit) as u32,
        )
        .unwrap();
        let out = HANDLE(said.as_raw_handle());
        SetHandleInformation(out, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT).unwrap();
        let mut at = HSTRING::from(format!("winsta0\\{place}")).to_vec();
        at.push(0);
        let start = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            lpDesktop: PWSTR(at.as_mut_ptr()),
            dwFlags: STARTF_USESTDHANDLES,
            hStdOutput: out,
            hStdError: out,
            ..Default::default()
        };
        let exe = std::env::current_exe().unwrap();
        let mut line: Vec<u16> = format!(
            "\"{}\" {name} --exact --nocapture --include-ignored --test-threads=1\0",
            exe.display()
        )
        .encode_utf16()
        .collect();
        // The new program takes its variables from this one.
        let _one = ENV.lock().unwrap_or_else(|e| e.into_inner());
        std::env::set_var(HERE, &place);
        let mut born = PROCESS_INFORMATION::default();
        let started = CreateProcessW(
            &HSTRING::from(exe.as_os_str()),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            true,
            CREATE_SUSPENDED | CREATE_NO_WINDOW,
            None,
            None,
            &start,
            &mut born,
        );
        std::env::remove_var(HERE);
        started.unwrap();
        let (process, thread) = (
            OwnedHandle::from_raw_handle(born.hProcess.0),
            OwnedHandle::from_raw_handle(born.hThread.0),
        );
        AssignProcessToJobObject(HANDLE(job.as_raw_handle()), born.hProcess).unwrap();
        ResumeThread(HANDLE(thread.as_raw_handle()));
        let done = WaitForSingleObject(HANDLE(process.as_raw_handle()), 120_000);
        let mut code = 0;
        if done == WAIT_OBJECT_0 {
            GetExitCodeProcess(HANDLE(process.as_raw_handle()), &mut code).unwrap();
        } else {
            code = u32::MAX;
        }
        // Ends whatever the test left running, and only that.
        drop(job);
        let _ = CloseDesktop(desk);
        code
    };
    let mut text = String::new();
    let _ = said.rewind();
    let _ = said.read_to_string(&mut text);
    print!("{text}");
    assert!(
        text.contains("1 passed"),
        "{name} did not run there: {code}"
    );
    assert_eq!(code, 0, "{name} failed on its own desktop");
}
static ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// A name that no other test has. Two of them can begin in one tick of the
/// clock.
fn once() -> String {
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let number = COUNT.fetch_add(1, Relaxed);
    format!("{}-{}-{number}", std::process::id(), crate::counter())
}
fn tempfile() -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    let path = std::env::temp_dir().join(format!("sable-stage-{}.txt", once()));
    std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        // Gone when the last handle closes.
        .custom_flags(0x0400_0000)
        .open(path)
        .unwrap()
}

/// A program of the test's own, on the desktop of the test.
pub struct App {
    child: Child,
    lines: mpsc::Receiver<String>,
    file: std::cell::Cell<Option<std::path::PathBuf>>,
    pub window: isize,
    pub pid: u32,
}
impl App {
    /// The window below, in a process of its own.
    pub fn own(kind: &str) -> Self {
        Self::of(&std::env::current_exe().unwrap(), kind)
    }
    /// The same, from a program file of this name.
    pub fn named(name: &str, kind: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("sable-stage-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(format!("{name}.exe"));
        std::fs::copy(std::env::current_exe().unwrap(), &file).unwrap();
        let app = Self::of(&file, kind);
        // It is in use until the app ends. The folder goes with the last.
        app.file.set(Some(file));
        app
    }
    fn of(file: &std::path::Path, kind: &str) -> Self {
        let mut command = Command::new(file);
        command
            .args(["stage::app", "--exact", "--nocapture", "--ignored"])
            .env(APP, kind);
        Self::start(command)
    }
    /// The stand-in for a music player, which `hands/player/player.cs` is. The
    /// compiler that comes with Windows makes it, once for each version of it.
    pub fn player(args: &[&str]) -> Self {
        let mut command = Command::new(player());
        command.args(args);
        Self::start(command)
    }
    /// Any program that prints `hwnd=<n>` when its window is there.
    pub fn start(mut command: Command) -> Self {
        assert!(here(), "a test program belongs on the test's own desktop");
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let out = child.stdout.take().unwrap();
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut app = Self {
            child,
            lines,
            file: Default::default(),
            window: 0,
            pid: 0,
        };
        let line = app
            .hears("hwnd=", Duration::from_secs(40))
            .expect("the test program showed no window");
        let number = line.split("hwnd=").nth(1).unwrap();
        let end = number
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(number.len());
        app.window = number[..end].parse().unwrap();
        unsafe { GetWindowThreadProcessId(HWND(app.window as _), Some(&mut app.pid)) };
        app
    }
    /// The next line the program prints that has this in it.
    pub fn hears(&self, what: &str, within: Duration) -> Option<String> {
        let end = std::time::Instant::now() + within;
        loop {
            let left = end.checked_duration_since(std::time::Instant::now())?;
            let line = self.lines.recv_timeout(left).ok()?;
            if line.contains(what) {
                return Some(line);
            }
        }
    }
    /// Everything it has printed since it was last asked.
    pub fn said(&self) -> Vec<String> {
        self.lines.try_iter().collect()
    }
}
impl Drop for App {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(file) = self.file.take() {
            let _ = std::fs::remove_file(&file);
            // Only when it is empty.
            let _ = file.parent().map(std::fs::remove_dir);
        }
    }
}

fn player() -> std::path::PathBuf {
    use std::{
        hash::{DefaultHasher, Hash, Hasher},
        os::windows::process::CommandExt,
    };
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../platform-win/src/hands/player/player.cs");
    let mut hash = DefaultHasher::new();
    std::fs::read(&source).unwrap().hash(&mut hash);
    let dir = std::env::current_exe().unwrap().with_file_name("players");
    let program = dir.join(format!("player-{:x}.exe", hash.finish()));
    if program.exists() {
        return program;
    }
    std::fs::create_dir_all(&dir).unwrap();
    let windows = std::env::var("SystemRoot").unwrap();
    let net = std::path::Path::new(&windows).join(r"Microsoft.NET\Framework64\v4.0.30319");
    let made = dir.join(format!("{}.exe", once()));
    let mut compiler = Command::new(net.join("csc.exe"));
    compiler
        .args(["/nologo", "/target:winexe", "/optimize+"])
        .arg(format!("/out:{}", made.display()))
        .arg(format!("/lib:{}", net.join("WPF").display()));
    for library in [
        "PresentationFramework",
        "PresentationCore",
        "WindowsBase",
        "System.Xaml",
        "UIAutomationTypes",
        "UIAutomationProvider",
    ] {
        compiler.arg(format!("/r:{library}.dll"));
    }
    let done = compiler
        // It takes no path with a slash in it.
        .arg("player.cs")
        .current_dir(source.parent().unwrap())
        .creation_flags(CREATE_NO_WINDOW.0)
        .output()
        .expect("the compiler of .NET Framework");
    let said = String::from_utf8_lossy(&done.stdout);
    assert!(done.status.success(), "{said}");
    // Another test may have made it meanwhile, and runs it.
    if std::fs::rename(&made, &program).is_err() {
        let _ = std::fs::remove_file(&made);
    }
    program
}

fn say(text: &str) {
    use std::io::Write;
    println!("{text}");
    let _ = std::io::stdout().flush();
}
const PLAY: usize = 101;
const DEEP: usize = 110;
const HANG: usize = 111;
const DIALOG: usize = 112;
/// Opens the box to search with, and the box with its label.
const FIND: usize = 120;
const FIND_BOX: [i32; 2] = [121, 122];
/// Stands for Ctrl+F, which no program can be sent on this desktop.
pub const PRESS_FIND: u32 = WM_APP + 1;
unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let find = m == WM_COMMAND && w.0 == FIND || m == PRESS_FIND;
    if find {
        for id in FIND_BOX {
            if let Ok(part) = GetDlgItem(Some(h), id) {
                let _ = ShowWindow(part, SW_SHOWNA);
            }
        }
        say(if m == WM_COMMAND {
            "find button"
        } else {
            "find keys"
        });
        return LRESULT(0);
    }
    match m {
        WM_COMMAND => {
            let (id, code) = (w.0 & 0xffff, w.0 >> 16);
            say(&format!("command {id} {code}"));
            let sender = HWND(l.0 as _);
            match id {
                PLAY => {
                    let mut now = [0u16; 16];
                    let n = GetWindowTextW(sender, &mut now) as usize;
                    let next = if now[..n] == *w!("Play").as_wide() {
                        w!("Pause")
                    } else {
                        w!("Play")
                    };
                    let _ = SetWindowTextW(sender, next);
                }
                HANG => std::thread::sleep(Duration::from_secs(30)),
                DIALOG => {
                    let _ = CreateWindowExW(
                        WS_EX_NOACTIVATE,
                        w!("SableStageWindow"),
                        w!("Second window"),
                        WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                        80,
                        80,
                        200,
                        120,
                        None,
                        None,
                        None,
                        None,
                    );
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_NOTIFY => {
            let about = &*(l.0 as *const NMHDR);
            say(&format!("notify {} {}", about.idFrom, about.code as i32));
            DefWindowProcW(h, m, w, l)
        }
        WM_ENTERMENULOOP => {
            say("menu");
            DefWindowProcW(h, m, w, l)
        }
        WM_ACTIVATE => {
            if w.0 & 0xffff != 0 {
                say("activated");
            }
            DefWindowProcW(h, m, w, l)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}
/// The controls that hold others and have no window for each: rows, tabs,
/// branches and tools.
unsafe fn classic(h: HWND, module: HINSTANCE) {
    let child = |class: PCWSTR, style: u32, top: i32, tall: i32, id: usize| {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!(""),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(style),
            10,
            top,
            400,
            tall,
            Some(h),
            Some(HMENU(id as _)),
            Some(module),
            None,
        )
        .unwrap()
    };
    let send = |to: HWND, message: u32, w: usize, l: isize| {
        SendMessageW(to, message, Some(WPARAM(w)), Some(LPARAM(l)))
    };
    let tools = child(
        w!("ToolbarWindow32"),
        CCS_NOPARENTALIGN as u32 | CCS_NORESIZE as u32,
        5,
        40,
        201,
    );
    send(tools, TB_BUTTONSTRUCTSIZE, size_of::<TBBUTTON>(), 0);
    for (id, name) in [(301, w!("Tool one")), (302, w!("Tool two"))] {
        let button = TBBUTTON {
            iBitmap: -2,
            idCommand: id,
            fsState: TBSTATE_ENABLED as u8,
            fsStyle: (BTNS_BUTTON | BTNS_AUTOSIZE) as u8,
            iString: name.as_ptr() as isize,
            ..Default::default()
        };
        send(tools, TB_ADDBUTTONSW, 1, &raw const button as isize);
    }
    let tabs = child(w!("SysTabControl32"), 0, 60, 60, 202);
    for (i, name) in [w!("First tab"), w!("Second tab")].into_iter().enumerate() {
        let tab = TCITEMW {
            mask: TCIF_TEXT,
            pszText: PWSTR(name.as_ptr() as _),
            ..Default::default()
        };
        send(tabs, TCM_INSERTITEMW, i, &raw const tab as isize);
    }
    let list = child(w!("SysListView32"), LVS_LIST | LVS_SINGLESEL, 130, 90, 203);
    for (i, name) in [w!("File one"), w!("File two")].into_iter().enumerate() {
        let item = LVITEMW {
            mask: LVIF_TEXT,
            iItem: i as i32,
            pszText: PWSTR(name.as_ptr() as _),
            ..Default::default()
        };
        send(list, LVM_INSERTITEMW, 0, &raw const item as isize);
    }
    let tree = child(
        w!("SysTreeView32"),
        TVS_HASBUTTONS | TVS_LINESATROOT,
        230,
        110,
        204,
    );
    let branch = |parent: isize, name: PCWSTR| {
        let mut item = TVINSERTSTRUCTW {
            hParent: HTREEITEM(parent),
            hInsertAfter: TVI_LAST,
            ..Default::default()
        };
        item.Anonymous.item.mask = TVIF_TEXT;
        item.Anonymous.item.pszText = PWSTR(name.as_ptr() as _);
        send(tree, TVM_INSERTITEMW, 0, &raw const item as isize).0
    };
    let top = branch(0, w!("Folder"));
    branch(top, w!("Inner"));
    branch(0, w!("Other folder"));
    let (bar, file) = (CreateMenu().unwrap(), CreatePopupMenu().unwrap());
    let _ = AppendMenuW(file, MF_STRING, 401, w!("Save copy"));
    let _ = AppendMenuW(bar, MF_POPUP, file.0 as usize, w!("Storage"));
    let _ = AppendMenuW(bar, MF_STRING, 402, w!("Refresh"));
    let _ = SetMenu(h, Some(bar));
}
/// The window most tests work: every kind of control Win32 has. It is started
/// by `App::own` and does nothing anywhere else.
#[test]
#[ignore = "started by other tests, on their own desktop"]
fn app() {
    let Ok(kind) = std::env::var(APP) else { return };
    assert!(here());
    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
        let _ = InitCommonControlsEx(&INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_WIN95_CLASSES | ICC_STANDARD_CLASSES,
        });
        let module: HINSTANCE = GetModuleHandleW(None).unwrap().into();
        let class = match kind.as_str() {
            "terminal" => w!("ConsoleWindowClass"),
            _ => w!("SableStageWindow"),
        };
        for name in [class, w!("SableStageWindow")] {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: module,
                lpszClassName: name,
                ..Default::default()
            });
        }
        let title = match kind.as_str() {
            "private" => w!("News - Browser (InPrivate)"),
            "mail" => w!("(2) Message to Anna"),
            _ => w!("Stage window"),
        };
        let fixed = kind == "fixed";
        let style = if fixed {
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU
        } else {
            WS_OVERLAPPEDWINDOW
        };
        let h = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            title,
            style,
            60,
            60,
            640,
            560,
            None,
            None,
            Some(module),
            None,
        )
        .unwrap();
        let child = |class: PCWSTR, text: PCWSTR, style: u32, y: i32, id: usize| {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                text,
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(style),
                10 + 210 * (y / 1000),
                y % 1000,
                200,
                24,
                Some(h),
                Some(HMENU(id as _)),
                Some(module),
                None,
            )
            .unwrap()
        };
        let (button, edit, label) = (w!("BUTTON"), w!("EDIT"), w!("STATIC"));
        if kind == "many" {
            for i in 0..400 {
                let name = HSTRING::from(format!("Button {i}"));
                let b = child(button, PCWSTR(name.as_ptr()), 0, 10, 1000 + i as usize);
                let _ = SetWindowPos(
                    b,
                    None,
                    10 + (i % 20) * 30,
                    10 + (i / 20) * 24,
                    28,
                    22,
                    SWP_NOZORDER,
                );
            }
        } else if kind == "classic" {
            classic(h, module);
        } else if kind.starts_with("notes") {
            // An editor whose search box is out of sight: "notes" has a
            // button for it, "notes keys" has none, "notes bare" has no box.
            child(label, w!("Message to the search team"), 0, 10, 0);
            child(edit, w!("words of the person"), WS_BORDER.0, 40, 119);
            if kind == "notes" {
                child(button, w!("Suchen"), 0, 70, FIND);
            }
            if kind != "notes bare" {
                let label = child(label, w!("Find"), 0, 100, FIND_BOX[1] as usize);
                let field = child(edit, w!(""), WS_BORDER.0, 130, FIND_BOX[0] as usize);
                for part in [label, field] {
                    let _ = ShowWindow(part, SW_HIDE);
                }
            }
        } else if kind == "mail" {
            // Two rows with a button of one name, a letter, and two buttons
            // that nothing but their place tells apart.
            child(label, w!("Junk"), 0, 10, 0);
            child(button, w!("Delete"), 0, 1010, 301);
            child(label, w!("Anna"), 0, 40, 0);
            child(button, w!("Delete"), 0, 1040, 302);
            child(label, w!("To"), 0, 70, 0);
            let to = child(w!("COMBOBOX"), w!(""), CBS_DROPDOWN as u32, 100, 303);
            let _ = SetWindowTextW(to, w!("anna@example.com"));
            child(label, w!("Message"), 0, 130, 0);
            child(edit, w!(""), WS_BORDER.0, 160, 304);
            child(button, w!("Send"), 0, 190, 305);
            child(button, w!("OK"), 0, 220, 306);
            child(button, w!("Delete it"), 0, 250, 307);
            child(button, w!("Delete it"), 0, 280, 308);
        } else {
            child(button, w!("Play"), 0, 10, PLAY);
            child(button, w!("Shuffle"), BS_AUTOCHECKBOX as u32, 40, 102);
            child(label, w!("Notes"), 0, 70, 0);
            child(edit, w!("old text"), WS_BORDER.0, 100, 103);
            child(label, w!("Search"), 0, 130, 0);
            child(edit, w!(""), WS_BORDER.0, 160, 104);
            child(label, w!("Password"), 0, 190, 0);
            child(
                edit,
                w!("hunter2"),
                WS_BORDER.0 | ES_PASSWORD as u32,
                220,
                105,
            );
            child(label, w!("Quality"), 0, 250, 0);
            let combo = child(
                w!("COMBOBOX"),
                w!(""),
                CBS_DROPDOWNLIST as u32 | WS_VSCROLL.0,
                280,
                106,
            );
            let list = child(
                w!("LISTBOX"),
                w!(""),
                WS_VSCROLL.0 | WS_BORDER.0 | LBS_NOTIFY as u32,
                310,
                107,
            );
            let _ = SetWindowPos(list, None, 10, 310, 200, 100, SWP_NOZORDER);
            for (to, message, n) in [(combo, CB_ADDSTRING, 3), (list, LB_ADDSTRING, 60)] {
                for i in 0..n {
                    let name = HSTRING::from(format!("Row {i}"));
                    SendMessageW(to, message, None, Some(LPARAM(name.as_ptr() as isize)));
                }
            }
            child(label, w!("Level"), 0, 420, 0);
            let slider = child(w!("msctls_trackbar32"), w!(""), 0, 450, 108);
            // From nought to a hundred.
            SendMessageW(
                slider,
                WM_USER + 6,
                Some(WPARAM(1)),
                Some(LPARAM(100 << 16)),
            );
            child(button, w!("Delete all"), 0, 1010, 109);
            child(button, w!("Deep"), 0, 1040, DEEP);
            child(button, w!("Hang"), 0, 1070, HANG);
            child(button, w!("New window"), 0, 1100, DIALOG);
            let off = child(button, w!("Not now"), 0, 1130, 113);
            let _ = EnableWindow(off, false);
            child(button, w!(""), 0, 1160, 114);
            child(button, w!("Play next"), 0, 1190, 115);
            child(button, w!("Twin"), 0, 1220, 116);
            child(button, w!("Twin"), 0, 1250, 117);
        }
        let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
        say(&format!("hwnd={}", h.0 as isize));
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

#[test]
fn a_stage_is_not_the_desktop_of_the_user() {
    {
        let _one = ENV.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(here(), std::env::var(HERE).is_ok());
    }
    run("stage::a_stage_is_not_the_desktop_of_the_user", || {
        assert!(here());
        let app = App::own("plain");
        assert!(app.window != 0 && app.pid != 0);
        // Nothing of the user's is in reach from here.
        let mut others = 0u32;
        unsafe extern "system" fn count(h: HWND, l: LPARAM) -> windows::core::BOOL {
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            let mut image = [0u16; 64];
            let n = GetClassNameW(h, &mut image).max(0) as usize;
            // The shell's own windows are on the user's desktop alone.
            if String::from_utf16_lossy(&image[..n]) == "Shell_TrayWnd" {
                *(l.0 as *mut u32) += 1;
            }
            true.into()
        }
        let _ = unsafe { EnumWindows(Some(count), LPARAM(&raw mut others as isize)) };
        assert_eq!(others, 0);
    });
}
