//! A place with a clipboard of its own, and another program in it.
//!
//! Windows keeps one clipboard for each window station, and whoever uses the
//! PC has theirs on the one with the screen. A test that copies something runs
//! in a process of its own that has gone over to another station before it
//! made a window. The other program is this one too, started once more.
use super::*;
use std::{
    cell::Cell,
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, Command, Stdio},
    time::Duration,
};
use windows::{
    core::{implement, Result, BOOL, HRESULT, HSTRING, PCWSTR, PWSTR},
    Win32::{
        System::{
            Com::*, Console::*, DataExchange::*, JobObjects::*, Memory::*, Ole::*,
            StationsAndDesktops::*, Threading::*,
        },
        UI::Shell::*,
    },
};

/// Set in the process of a test, and says what another program is to do.
const APART: &str = "SABLE_FILES_APART";
const OTHER: &str = "SABLE_FILES_OTHER";
const WHAT: &str = "SABLE_FILES_OTHER_WHAT";
/// The value of the first for the process that is on the other station.
const THERE: &str = "there";
const HOW: [&str; 4] = [
    "--exact",
    "--nocapture",
    "--include-ignored",
    "--test-threads=1",
];
/// As long as a test may take, and the wait for all those before it.
const LONG: u32 = 100_000;
const TURN: u32 = 6 * LONG;

/// The station of this process.
fn station() -> String {
    let mut name = [0u16; 64];
    unsafe {
        GetUserObjectInformationW(
            HANDLE(GetProcessWindowStation().unwrap().0),
            UOI_NAME,
            Some(name.as_mut_ptr().cast()),
            size_of_val(&name) as u32,
            None,
        )
        .unwrap()
    }
    let end = name.iter().position(|u| *u == 0).unwrap();
    String::from_utf16_lossy(&name[..end])
}
/// This process is not where the screen is.
pub fn is_apart() -> bool {
    !station().eq_ignore_ascii_case("winsta0")
}
/// Go over to a station without a screen, and start the test there. A process
/// that only goes over has threads on both sides.
fn go_over(test: &str) {
    const ALL: u32 = 0x37f | 0xf_0000;
    unsafe {
        // Without a name it is that of this logon, for every process that
        // asks.
        let station = CreateWindowStationW(PCWSTR::null(), 0, ALL, None).unwrap();
        SetProcessWindowStation(station).unwrap()
    }
    assert!(is_apart());
    // The station is one for all, so the tests go one after another.
    let turn = HSTRING::from(r"Local\sable-files-tests-apart");
    let turn = Process(unsafe { CreateMutexW(None, false, &turn) }.unwrap());
    unsafe { WaitForSingleObject(turn.0, TURN) };
    let place = format!(r"{}\{}", station(), on_stage(super::super::stage::name));
    let mut place = HSTRING::from(place).to_vec();
    place.push(0);
    let exe = std::env::current_exe().unwrap();
    let line = format!("\"{}\" {test} {}\0", exe.display(), HOW.join(" "));
    let mut line: Vec<u16> = line.encode_utf16().collect();
    let mut code = 1;
    unsafe {
        // Whatever it started ends with this process.
        let job = Process(CreateJobObjectW(None, None).unwrap());
        let mut limit = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limit.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            (&raw const limit).cast(),
            size_of_val(&limit) as u32,
        )
        .unwrap();
        let start = STARTUPINFOW {
            cb: size_of::<STARTUPINFOW>() as u32,
            lpDesktop: PWSTR(place.as_mut_ptr()),
            dwFlags: STARTF_USESTDHANDLES,
            hStdOutput: GetStdHandle(STD_OUTPUT_HANDLE).unwrap(),
            hStdError: GetStdHandle(STD_ERROR_HANDLE).unwrap(),
            ..Default::default()
        };
        let mut info = PROCESS_INFORMATION::default();
        std::env::set_var(APART, THERE);
        CreateProcessW(
            PCWSTR::null(),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            true,
            CREATE_NO_WINDOW | CREATE_SUSPENDED,
            None,
            PCWSTR::null(),
            &start,
            &mut info,
        )
        .unwrap();
        let (process, thread) = (Process(info.hProcess), Process(info.hThread));
        AssignProcessToJobObject(job.0, process.0).unwrap();
        ResumeThread(thread.0);
        WaitForSingleObject(process.0, LONG);
        let _ = GetExitCodeProcess(process.0, &mut code);
        let _ = ReleaseMutex(turn.0);
    }
    assert_eq!(code, 0)
}
/// Run on a thread for windows, on the desktop this process was started on.
fn with_windows(work: impl FnOnce() + Send) {
    std::thread::scope(|s| {
        let done = s.spawn(|| unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            work();
            CoUninitialize()
        });
        done.join().unwrap()
    })
}
/// Run a test where no clipboard of anybody's is. It has to be called from
/// the test itself, whose name is that of its thread.
pub fn apart(test: impl FnOnce() + Send) {
    let thread = std::thread::current();
    let name = thread.name().expect("the name of the test").to_owned();
    match std::env::var(APART).as_deref() {
        Ok(THERE) => {
            assert!(is_apart());
            return with_windows(test);
        }
        Ok(_) => return go_over(&name),
        Err(_) => {}
    }
    let mut child = again(&name, APART, "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let read = |mut from: Box<dyn std::io::Read + Send>| {
        std::thread::spawn(move || {
            let mut text = String::new();
            let _ = from.read_to_string(&mut text);
            text
        })
    };
    let out = read(Box::new(child.stdout.take().unwrap()));
    let err = read(Box::new(child.stderr.take().unwrap()));
    let end = std::time::Instant::now() + Duration::from_millis(u64::from(TURN + LONG));
    let code = loop {
        match child.try_wait().unwrap() {
            Some(code) => break Some(code),
            None if std::time::Instant::now() > end => {
                let _ = child.kill();
                break None;
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    let (out, err) = (out.join().unwrap(), err.join().unwrap());
    // The one that goes over, and the test itself.
    let ran = out.matches("1 passed").count() == 2;
    assert!(
        code.is_some_and(|c| c.success()) && ran,
        "{code:?}\n{out}\n{err}"
    );
    print!("{out}")
}
fn again(test: &str, key: &str, value: &str) -> Command {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.arg(test).args(HOW).env(key, value);
    command
}

/// Another program on the same clipboard.
pub struct Other {
    child: Child,
    lines: mpsc::Receiver<String>,
    /// What it has said and nobody has asked for so far.
    said: RefCell<Vec<String>>,
    says: ChildStdin,
}
impl Other {
    /// `what` is one of the kinds below, and `files` what it is about.
    pub fn new(what: &str, files: &[PathBuf]) -> Self {
        let list: Vec<String> = files.iter().map(|f| f.display().to_string()).collect();
        let mut child = again(
            "files_window::moving::tests::apart::another_program",
            OTHER,
            what,
        )
        .env(WHAT, list.join("|"))
        .env_remove(APART)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
        let (out, says) = (child.stdout.take().unwrap(), child.stdin.take().unwrap());
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(|l| l.ok()) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let other = Self {
            child,
            lines,
            said: RefCell::default(),
            says,
        };
        other.hears("ready");
        other
    }
    /// Wait until it says something that begins so, and return the rest.
    pub fn hears(&self, what: &str) -> String {
        let end = std::time::Instant::now() + Duration::from_secs(20);
        loop {
            let left = end.saturating_duration_since(std::time::Instant::now());
            let line = self.lines.recv_timeout(left);
            let line = line.unwrap_or_else(|_| panic!("the other program never said {what}"));
            // The first of them follows what the frame of the tests writes.
            if let Some(at) = line.find(what) {
                return line[at + what.len()..].trim().into();
            }
        }
    }
    /// The same while the windows of this thread live on: the other one may
    /// wait for them.
    pub fn answers(&self, what: &str) -> String {
        let end = std::time::Instant::now() + Duration::from_secs(20);
        while std::time::Instant::now() < end {
            settle(5);
            if let Some(rest) = self.heard(what) {
                return rest;
            }
        }
        panic!("the other program never said {what}")
    }
    /// The same without any wait. What else it has said is kept.
    pub fn heard(&self, what: &str) -> Option<String> {
        let mut said = self.said.borrow_mut();
        said.extend(self.lines.try_iter());
        let i = said.iter().position(|l| l.contains(what))?;
        let line = said.remove(i);
        Some(line[line.find(what)? + what.len()..].trim().into())
    }
    pub fn tell(&mut self, what: &str) {
        writeln!(self.says, "{what}").unwrap();
        self.says.flush().unwrap()
    }
}
impl Drop for Other {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// What the other program does. It takes its messages until it is told to go
/// on, or ended.
#[test]
#[ignore = "The other program of the tests beside it"]
fn another_program() {
    let Ok(what) = std::env::var(OTHER) else {
        return;
    };
    let files = std::env::var(WHAT).unwrap_or_default();
    let files: Vec<PathBuf> = files
        .split('|')
        .filter(|f| !f.is_empty())
        .map(Into::into)
        .collect();
    assert!(is_apart());
    with_windows(move || run(&what, files))
}
fn say(what: &str) {
    println!("{what}");
    std::io::stdout().flush().unwrap()
}
/// Take messages until a line comes in, which is returned.
fn told() -> String {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
        let _ = tx.send(line);
    });
    loop {
        pump(5);
        if let Ok(line) = rx.try_recv() {
            return line.trim().into();
        }
    }
}
/// Take the messages of this thread for a while.
pub fn pump(ms: u64) {
    let end = std::time::Instant::now() + Duration::from_millis(ms);
    loop {
        let mut msg = MSG::default();
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if std::time::Instant::now() > end {
            return;
        }
        std::thread::sleep(Duration::from_millis(1))
    }
}
fn effect(object: &IDataObject, name: &str) -> Option<u32> {
    unsafe {
        let medium = object.GetData(&of(name, -1, TYMED_HGLOBAL)).ok()?;
        let at = GlobalLock(medium.u.hGlobal).cast::<u32>();
        Some(at.read_unaligned())
    }
}
pub fn set(object: &IDataObject, name: &str, effect: u32) {
    unsafe {
        let medium = memory(&effect.to_le_bytes());
        object
            .SetData(&of(name, -1, TYMED_HGLOBAL), &medium, true)
            .unwrap()
    }
}
fn of(name: &str, part: i32, tymed: TYMED) -> FORMATETC {
    let kind = match name {
        "files" => CF_HDROP.0,
        name => unsafe { RegisterClipboardFormatW(&HSTRING::from(name)) as u16 },
    };
    FORMATETC {
        cfFormat: kind,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: part,
        tymed: tymed.0 as u32,
    }
}
fn memory(bytes: &[u8]) -> STGMEDIUM {
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).unwrap();
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), GlobalLock(h).cast(), bytes.len());
        let _ = GlobalUnlock(h);
        STGMEDIUM {
            tymed: TYMED_HGLOBAL.0 as u32,
            u: STGMEDIUM_0 { hGlobal: h },
            ..Default::default()
        }
    }
}

/// Somebody else may have the clipboard open for a moment, as our own window
/// has when it hears of something new there. Every program tries again.
fn tries<T>(mut open: impl FnMut() -> windows::core::Result<T>) -> T {
    let end = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        match open() {
            Ok(it) => return it,
            Err(e) => assert!(std::time::Instant::now() < end, "{e}"),
        }
        pump(10)
    }
}
fn run(what: &str, files: Vec<PathBuf>) {
    unsafe { OleInitialize(None).unwrap() };
    match what {
        // Puts files there, as Explorer does, and hears what became of them.
        // Without any it hangs as soon as it is asked for them.
        "copies" | "cuts" => {
            let wants = if what == "cuts" { 2 } else { 5 };
            let object: IDataObject = Files {
                files: files.clone(),
                wants,
                later: None,
            }
            .into();
            tries(|| unsafe { OleSetClipboard(&object) });
            say("ready");
            told();
        }
        // Pastes what is there, as Explorer does: moves the files itself where
        // they were cut, and says so.
        "pastes" => {
            say("ready");
            let how = told();
            let object = tries(|| unsafe { OleGetClipboard() });
            let wants = effect(&object, "Preferred DropEffect");
            let there = platform_win::exchange::Offer::of(&object).files().unwrap();
            for file in &there {
                let to = files[0].join(file.file_name().unwrap());
                match (&*how, wants) {
                    ("move", Some(2)) => std::fs::rename(file, to).unwrap(),
                    _ => {
                        std::fs::copy(file, to).unwrap();
                    }
                }
            }
            match &*how {
                // It has moved them, so nothing is left to remove.
                "move" => {
                    set(&object, "Performed DropEffect", 0);
                    set(&object, "Paste Succeeded", 0)
                }
                // It has copied them, and leaves the rest to the source.
                "leave" => {
                    set(&object, "Performed DropEffect", 2);
                    set(&object, "Paste Succeeded", 2)
                }
                _ => {}
            }
            say(&format!("pasted {} {wants:?}", there.len()));
            told();
        }
        // Promises files that nobody has written yet.
        "promises" => {
            let all = files.iter().map(|f| f.display().to_string()).collect();
            let (later, takes) = (None, Duration::ZERO);
            let object: IDataObject = Promises { all, later, takes }.into();
            tries(|| unsafe { OleSetClipboard(&object) });
            say("ready");
            told();
        }
        "text" => {
            let _ = platform_win::clipboard::text(window(), &files[0].display().to_string());
            say("ready");
            told();
        }
        "picture" => {
            let pixels = [9, 9, 9, 255, 1, 2, 3, 255];
            let _ = platform_win::clipboard::image(window(), 2, 1, &pixels, None);
            say("ready");
            told();
        }
        // Says that there are files, and has nothing when it is asked.
        "forgets" => unsafe {
            tries(|| OpenClipboard(Some(window())));
            EmptyClipboard().unwrap();
            SetClipboardData(CF_HDROP.0.into(), None).ok();
            let wants = memory(&2u32.to_le_bytes());
            let kind = RegisterClipboardFormatW(&HSTRING::from("Preferred DropEffect"));
            SetClipboardData(kind, Some(HANDLE(wants.u.hGlobal.0))).unwrap();
            CloseClipboard().unwrap();
            say("ready");
            // Windows asks its window, which has to answer.
            told();
        },
        // Has the clipboard open and does not let go of it.
        "holds" => unsafe {
            tries(|| OpenClipboard(Some(window())));
            say("ready");
            let mut line = String::new();
            let _ = std::io::stdin().read_line(&mut line);
            CloseClipboard().unwrap();
            say("let go");
            told();
        },
        what if what.starts_with("drags") => drags::run(what, files),
        other => panic!("{other}"),
    }
}
fn window() -> HWND {
    thread_local!(static MADE: Cell<isize> = const { Cell::new(0) });
    if MADE.get() == 0 {
        let made = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                windows::core::w!("STATIC"),
                windows::core::w!("Other"),
                WS_OVERLAPPED,
                0,
                0,
                9,
                9,
                None,
                None,
                None,
                None,
            )
        };
        MADE.set(made.unwrap().0 as isize)
    }
    HWND(MADE.get() as _)
}

/// Files of another program, which says what is done with them.
#[implement(IDataObject, IDataObjectAsyncCapability, Agile = false)]
struct Files {
    files: Vec<PathBuf>,
    wants: u32,
    /// Whoever takes them may go on reading after the drop. It says whether
    /// somebody does.
    later: Option<Cell<bool>>,
}
/// Files it only promises. Each is `name>content`, and a content that ends in
/// `…` breaks off there. `name/` is a folder.
#[implement(IDataObject, IDataObjectAsyncCapability, Agile = false)]
struct Promises {
    all: Vec<String>,
    later: Option<Cell<bool>>,
    /// So long it does nothing else before it gives one of them.
    takes: Duration,
}
impl Promises {
    fn parts(&self, i: usize) -> (&str, &str) {
        self.all[i].split_once('>').unwrap_or((&self.all[i], ""))
    }
    fn list(&self) -> Vec<u8> {
        let mut out = (self.all.len() as u32).to_le_bytes().to_vec();
        for i in 0..self.all.len() {
            let (name, text) = self.parts(i);
            let folder = name.ends_with('/');
            let mut letters = [0u16; 260];
            let name = name.trim_end_matches('/').encode_utf16();
            letters.iter_mut().zip(name).for_each(|(to, u)| *to = u);
            let d = FILEDESCRIPTORW {
                dwFlags: (FD_ATTRIBUTES.0 | FD_FILESIZE.0) as u32,
                dwFileAttributes: if folder { 0x10 } else { 0x80 },
                nFileSizeLow: text.len() as u32,
                cFileName: letters,
                ..Default::default()
            };
            let at = (&raw const d).cast::<u8>();
            let bytes = unsafe { std::slice::from_raw_parts(at, size_of::<FILEDESCRIPTORW>()) };
            out.extend(bytes)
        }
        out
    }
    fn stream(&self, i: usize) -> Result<STGMEDIUM> {
        std::thread::sleep(self.takes);
        let (_, text) = self.parts(i);
        let whole = text.strip_suffix('…');
        let stream = unsafe { SHCreateMemStream(Some(whole.unwrap_or(text).as_bytes())) };
        let stream = stream.ok_or(E_OUTOFMEMORY)?;
        Ok(STGMEDIUM {
            tymed: TYMED_ISTREAM.0 as u32,
            u: STGMEDIUM_0 {
                pstm: std::mem::ManuallyDrop::new(Some(stream)),
            },
            ..Default::default()
        })
    }
}
fn same(a: &FORMATETC, b: FORMATETC) -> bool {
    a.cfFormat == b.cfFormat && a.tymed & b.tymed != 0
}
macro_rules! object {
    ($name:ident, $get:expr, $said:expr, $all:expr) => {
        #[allow(non_snake_case)]
        impl IDataObject_Impl for $name {
            fn GetData(&self, f: *const FORMATETC) -> Result<STGMEDIUM> {
                $get(self, unsafe { &*f })
            }
            fn GetDataHere(&self, _: *const FORMATETC, _: *mut STGMEDIUM) -> Result<()> {
                Err(E_NOTIMPL.into())
            }
            fn QueryGetData(&self, f: *const FORMATETC) -> HRESULT {
                let all: Vec<FORMATETC> = $all;
                match all.iter().any(|a| same(unsafe { &*f }, *a)) {
                    true => S_OK,
                    false => DV_E_FORMATETC,
                }
            }
            fn GetCanonicalFormatEtc(&self, _: *const FORMATETC, _: *mut FORMATETC) -> HRESULT {
                E_NOTIMPL
            }
            fn SetData(&self, f: *const FORMATETC, m: *const STGMEDIUM, _: BOOL) -> Result<()> {
                $said(unsafe { &*f }, unsafe { &*m });
                Ok(())
            }
            fn EnumFormatEtc(&self, _: u32) -> Result<IEnumFORMATETC> {
                let all: Vec<FORMATETC> = $all;
                unsafe { SHCreateStdEnumFmtEtc(&all) }
            }
            fn DAdvise(
                &self,
                _: *const FORMATETC,
                _: u32,
                _: windows::core::Ref<IAdviseSink>,
            ) -> Result<u32> {
                Err(OLE_E_ADVISENOTSUPPORTED.into())
            }
            fn DUnadvise(&self, _: u32) -> Result<()> {
                Err(OLE_E_ADVISENOTSUPPORTED.into())
            }
            fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> {
                Err(OLE_E_ADVISENOTSUPPORTED.into())
            }
        }
    };
}
/// What it is told goes to the test.
fn hears(f: &FORMATETC, m: &STGMEDIUM) {
    for name in [
        "Performed DropEffect",
        "Paste Succeeded",
        "Logical Performed DropEffect",
    ] {
        if f.cfFormat == of(name, -1, TYMED_HGLOBAL).cfFormat {
            let effect = unsafe { *GlobalLock(m.u.hGlobal).cast::<u32>() };
            say(&format!("{name} {effect}"))
        }
    }
}
object!(
    Files_Impl,
    |me: &Files_Impl, f: &FORMATETC| match f.cfFormat {
        k if k == CF_HDROP.0 => {
            if me.files.is_empty() {
                std::thread::sleep(Duration::from_secs(60))
            }
            Ok(memory(&platform_win::exchange::list_of(&me.files)))
        }
        k if k == of("Preferred DropEffect", -1, TYMED_HGLOBAL).cfFormat => {
            Ok(memory(&me.wants.to_le_bytes()))
        }
        _ => Err(DV_E_FORMATETC.into()),
    },
    hears,
    vec![
        of("files", -1, TYMED_HGLOBAL),
        of("Preferred DropEffect", -1, TYMED_HGLOBAL)
    ]
);
object!(
    Promises_Impl,
    |me: &Promises_Impl, f: &FORMATETC| {
        if f.cfFormat == of("FileGroupDescriptorW", -1, TYMED_HGLOBAL).cfFormat {
            Ok(memory(&me.list()))
        } else if f.cfFormat == of("FileContents", 0, TYMED_ISTREAM).cfFormat {
            me.stream(f.lindex.max(0) as usize)
        } else if f.cfFormat == of("ZoneIdentifier", -1, TYMED_HGLOBAL).cfFormat {
            Ok(memory(&3u32.to_le_bytes()))
        } else {
            Err(DV_E_FORMATETC.into())
        }
    },
    hears,
    vec![
        of("FileGroupDescriptorW", -1, TYMED_HGLOBAL),
        of("FileContents", -1, TYMED_ISTREAM),
        of("ZoneIdentifier", -1, TYMED_HGLOBAL)
    ]
);
// Below the macros it uses.
pub mod drags;
