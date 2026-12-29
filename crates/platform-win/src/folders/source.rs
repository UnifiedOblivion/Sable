//! Where the watch gets its windows, and what it does to the desktop.
//!
//! A test brings windows of its own, so that none ever hides, closes or hands
//! over a window of whoever runs it, and none takes the keyboard.
use super::{
    arrival::{program, shown, Kin, Shown, Started, Told},
    explorer::Reader,
    leave::Marks,
    rules::{Hands, Look, Place},
    *,
};
use windows::Win32::System::SystemInformation::GetTickCount;

pub const FOLDER_WINDOW: &str = "CabinetWClass";
pub const TAB: &str = "ShellTabWindowClass";

pub trait Source: Send + Sync + 'static {
    /// The class of a folder window, and of a tab in one.
    fn classes(&self) -> [&'static str; 2];
    /// Whether windows of these classes are believed when they belong to
    /// this process. Any program may name its windows as it likes.
    fn trusts(&self, process: u32) -> bool;
    fn manager(&self) -> Option<FileManager>;
    /// Reads one tab of a window, or the window where it has none yet. Made
    /// and used on one thread.
    fn reader(&self, window: isize, tab: Option<isize>) -> Box<dyn FnMut() -> Look>;
    fn hands(&self) -> Hands;
    /// The window that has the keyboard.
    fn front(&self) -> isize;
    /// Give a window the keyboard. True when it has it.
    fn bring(&self, window: isize) -> bool;
    /// Something is being typed in this window.
    fn typing(&self, window: isize) -> bool;
    fn start(
        &self,
        manager: &FileManager,
        place: &Place,
        chosen: &[PathBuf],
    ) -> Option<Box<dyn Started>>;
    fn shown(&self) -> Shown;
    /// Something was sent to Explorer a moment ago. A new window may be that.
    fn sending(&self) -> bool {
        false
    }
    /// This was sent to Explorer, and stays there. True once for each time.
    fn sent(&self, _: &Place) -> bool {
        false
    }
}

/// The one in the Windows folder, and no other program of that name.
pub fn is_explorer(program: &Path) -> bool {
    same_file(program, &windows_folder().join("explorer.exe"))
}
/// File Explorer, and the desktop as it is. With what was sent there, for a
/// watch.
pub struct Explorer(pub Option<Marks>);
impl Source for Explorer {
    fn classes(&self) -> [&'static str; 2] {
        [FOLDER_WINDOW, TAB]
    }
    fn trusts(&self, process: u32) -> bool {
        program(process).is_some_and(|p| is_explorer(&p))
    }
    fn manager(&self) -> Option<FileManager> {
        FileManager::current()
    }
    fn reader(&self, window: isize, tab: Option<isize>) -> Box<dyn FnMut() -> Look> {
        let mut reader = Reader::new(handle(window), tab.map(handle));
        Box::new(move || reader.look())
    }
    fn hands(&self) -> Hands {
        unsafe {
            let key = |key: VIRTUAL_KEY| GetAsyncKeyState(key.0 as i32) as u16;
            // The lowest bit says that it was pressed since it was last
            // asked for, which is each time a window comes to the front.
            let lately = |k| key(k) & 0x8001 != 0;
            let button = [VK_LBUTTON, VK_MBUTTON, VK_RBUTTON].map(lately);
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            let mut last = LASTINPUTINFO {
                cbSize: size_of::<LASTINPUTINFO>() as u32,
                ..Default::default()
            };
            let _ = GetLastInputInfo(&mut last);
            let idle = GetTickCount().wrapping_sub(last.dwTime);
            Hands {
                shift: key(VK_SHIFT) & 0x8000 != 0,
                ctrl: lately(VK_CONTROL),
                button: button.contains(&true),
                over: GetAncestor(WindowFromPoint(at), GA_ROOT).0 as isize,
                idle: Duration::from_millis(idle.into()),
            }
        }
    }
    fn front(&self) -> isize {
        unsafe { GetForegroundWindow() }.0 as isize
    }
    /// Windows gives the keyboard to whom the user is working with, and
    /// refuses a program in the background. This one speaks for the window
    /// that has it now: the two threads share their input for a moment. Right
    /// after a click or a key Windows refuses that too, and listens to the
    /// program the last input came from. That is this one after an input that
    /// moves and presses nothing.
    fn bring(&self, window: isize) -> bool {
        let (to, front) = (handle(window), handle(self.front()));
        let given = unsafe {
            // Neither may hold this up.
            if IsHungAppWindow(to).as_bool() || IsHungAppWindow(front).as_bool() {
                return false;
            }
            let (me, theirs) = (GetCurrentThreadId(), maker(front).0);
            let joined = theirs != 0 && AttachThreadInput(me, theirs, true).as_bool();
            let mut given = SetForegroundWindow(to).as_bool();
            if !given {
                let nothing = INPUT {
                    r#type: INPUT_MOUSE,
                    ..Default::default()
                };
                SendInput(&[nothing], size_of::<INPUT>() as i32);
                given = SetForegroundWindow(to).as_bool();
            }
            if joined {
                let _ = AttachThreadInput(me, theirs, false);
            }
            given
        };
        given && lands(window, || self.front())
    }
    fn typing(&self, window: isize) -> bool {
        let mut gui = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        let known = unsafe { GetGUIThreadInfo(maker(handle(window)).0, &mut gui) };
        // A file is renamed in a field of this class.
        known.is_ok() && is(gui.hwndFocus, "Edit")
    }
    fn start(
        &self,
        manager: &FileManager,
        place: &Place,
        chosen: &[PathBuf],
    ) -> Option<Box<dyn Started>> {
        start_in(manager, place, chosen, crate::listing::out_of_reach)
    }
    fn shown(&self) -> Shown {
        shown()
    }
    fn sending(&self) -> bool {
        self.0.as_ref().is_some_and(Marks::any)
    }
    fn sent(&self, place: &Place) -> bool {
        self.0.as_ref().is_some_and(|marks| marks.takes(place))
    }
}

/// Check links once, here on the worker, before the file manager can open a
/// folder or inspect a selected file on a drive left alone. Sable gets only
/// names, so every one must be a direct child of the folder it will show.
fn start_in(
    manager: &FileManager,
    place: &Place,
    chosen: &[PathBuf],
    out_of_reach: impl Fn(&Path) -> bool,
) -> Option<Box<dyn Started>> {
    let folder = match place {
        Place::Folder(folder) => Some(folder.as_path()),
        Place::Home if chosen.is_empty() => None,
        Place::Home => return None,
    };
    if folder.is_some_and(&out_of_reach)
        || chosen
            .iter()
            .any(|file| file.parent() != folder || out_of_reach(file))
    {
        return None;
    }
    if manager.own {
        let names = chosen
            .iter()
            .map(|file| file.file_name().map(OsString::from))
            .collect::<Option<Vec<_>>>()?;
        return Some(Box::new(Told(here()?(folder, &names)?)));
    }
    let process = match (place, chosen) {
        (Place::Home, []) => manager.open_home(),
        (Place::Folder(_), [file]) => manager.show(file),
        (Place::Folder(folder), []) => manager.open(folder),
        _ => None,
    }?;
    Some(Box::new(Kin::new(manager.clone(), process)))
}

/// Whether a window that was given the keyboard has it. Its program has to
/// take it first, and until then Windows names no window in front at all. On
/// a busy PC that is a while.
fn lands(window: isize, front: impl Fn() -> isize) -> bool {
    let end = Instant::now() + Duration::from_millis(250);
    loop {
        if front() == window {
            return true;
        }
        if Instant::now() >= end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(1))
    }
}
pub fn is(h: HWND, class: &str) -> bool {
    let mut name = [0u16; 32];
    let len = unsafe { GetClassNameW(h, &mut name) } as usize;
    name[..len.min(name.len())]
        .iter()
        .copied()
        .eq(class.encode_utf16())
}
/// The thread and the process that made a window.
pub fn maker(h: HWND) -> (u32, u32) {
    let mut process = 0;
    let thread = unsafe { GetWindowThreadProcessId(h, Some(&mut process)) };
    (thread, process)
}
fn children(of: Option<HWND>, class: &str) -> Vec<HWND> {
    let class = HSTRING::from(class);
    let mut all = vec![];
    let mut last = None;
    while let Ok(h) = unsafe { FindWindowExW(of, last, &class, None) } {
        all.push(h);
        last = Some(h)
    }
    all
}
/// The folder windows that are open.
pub fn open_windows(class: &str) -> Vec<HWND> {
    children(None, class)
}
/// The tabs of a folder window, in no order that means anything.
pub fn tabs(window: HWND, class: &str) -> Vec<HWND> {
    children(Some(window), class)
}

#[test]
fn sable_gets_every_name_in_order_or_no_request() {
    let _alone = veil::alone();
    let mut manager = FileManager::sample(r"C:\Tools\sable.exe");
    manager.own = true;
    let folder = Path::new(r"C:\Plans");
    let place = Place::Folder(folder.into());
    let files = [
        folder.join("two words.txt"),
        folder.join("一"),
        folder.join("three"),
    ];
    let told = Arc::new(Mutex::new(vec![]));
    let got = told.clone();
    show_here(Some(Arc::new(move |folder, names| {
        got.lock()
            .unwrap()
            .push((folder.map(Path::to_owned), names.to_vec()));
        Some(7)
    })));
    let allowed = |_: &Path| false;
    let start = start_in(&manager, &place, &files, allowed);
    let blocked = start_in(&manager, &place, &files, |path| path == files[1]);
    let elsewhere = [files[0].clone(), folder.join(r"other\one")];
    let mixed = start_in(&manager, &place, &elsewhere, allowed);
    let home = start_in(&manager, &Place::Home, &files, allowed);
    show_here(None);
    assert_eq!(start.unwrap().window(), Some(7));
    assert!(blocked.is_none() && mixed.is_none() && home.is_none());
    let names = vec![OsString::from("two words.txt"), "一".into(), "three".into()];
    assert_eq!(*told.lock().unwrap(), [(Some(folder.into()), names)]);
}

#[test]
fn a_program_takes_a_moment_to_get_the_keyboard() {
    let looks = std::cell::Cell::new(0);
    let nobody_yet = || {
        looks.set(looks.get() + 1);
        if looks.get() > 2 {
            7
        } else {
            0
        }
    };
    assert!(lands(7, nobody_yet));
    let from = Instant::now();
    assert!(!lands(7, || 9));
    assert!(from.elapsed() < Duration::from_secs(1));
}
