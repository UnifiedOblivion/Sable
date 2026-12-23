//! Catches the folders that reach File Explorer all the same.
//!
//! Programs start `explorer.exe` by name, and some places are Explorer's
//! whatever Windows' own setting says. While the watch is on, a new Explorer
//! window for an ordinary folder is hidden as it is made, read, and closed
//! once the file manager has opened the same folder.
//!
//! It all happens on one thread that sleeps until Explorer reports that it
//! has made a window. Each window is then followed on a thread of its own,
//! which is the only one that waits for Explorer to answer.
pub use super::veil::{held, let_go_all};
use super::{
    explorer::Reader,
    rules::{Desk, End, Look, Place, GUARD},
    veil::Veil,
    *,
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering::SeqCst},
        mpsc, Arc, Mutex,
    },
};
use windows::Win32::{System::Threading::*, UI::Accessibility::*};

/// The host says that a window has appeared: `wparam` is the window.
const APPEARED: u32 = WM_APP + 1;
/// One more window stays with Explorer: its tabs are to be heard.
const KEPT: u32 = WM_APP + 2;
/// How often a window on its way is looked at.
const STEP: Duration = Duration::from_millis(8);

/// What the watch knows about Explorer's windows.
#[derive(Default)]
struct Windows {
    /// Left with Explorer: open before the watch began, or kept for a reason
    /// of its own.
    kept: HashMap<isize, Kept>,
    /// On their way to the file manager.
    busy: HashSet<isize>,
    /// The window in front, and since when.
    front: Option<(isize, Instant)>,
}
struct Kept {
    /// The thread that made it. A window's number is used again once it has
    /// closed, and then by another thread.
    thread: u32,
    since: Instant,
}
impl Windows {
    /// Whether a window that has come to the front, or into sight, is new
    /// and so to be followed. With Shift held it stays with Explorer.
    fn takes(&mut self, window: isize, thread: u32, shift: bool, now: Instant) -> bool {
        let known = self.kept.get(&window).is_some_and(|k| k.thread == thread);
        if known || self.busy.contains(&window) {
            return false;
        }
        if shift {
            self.keep(window, thread, now);
            return false;
        }
        self.busy.insert(window)
    }
    fn keep(&mut self, window: isize, thread: u32, since: Instant) {
        self.busy.remove(&window);
        self.kept.insert(window, Kept { thread, since });
    }
    /// How long an open window has been in front, for a tab made in it. The
    /// first tab of a new window is that window's, and follows it.
    fn front_for(&self, window: isize, made: Instant) -> Option<Option<Duration>> {
        let kept = self.kept.get(&window)?;
        (kept.since < made).then(|| {
            self.front
                .filter(|f| f.0 == window)
                .map(|f| made.saturating_duration_since(f.1))
        })
    }
}
#[derive(Default)]
struct Shared {
    windows: Mutex<Windows>,
    stopped: AtomicBool,
    /// How many entries of the file manager's are in Windows' own list now.
    listed: AtomicU32,
    /// The thread that listens.
    thread: u32,
}
impl Shared {
    fn windows(&self) -> std::sync::MutexGuard<'_, Windows> {
        self.windows.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn tell(&self, message: u32) {
        unsafe {
            let _ = PostThreadMessageW(self.thread, message, WPARAM(0), LPARAM(0));
        }
    }
    fn keep(&self, raw: isize) {
        let (thread, _) = maker(handle(raw));
        self.windows().keep(raw, thread, Instant::now());
        self.tell(KEPT)
    }
}

fn is(h: HWND, class: &str) -> bool {
    let mut name = [0u16; 32];
    let len = unsafe { GetClassNameW(h, &mut name) } as usize;
    name[..len.min(name.len())]
        .iter()
        .copied()
        .eq(class.encode_utf16())
}
const FOLDER_WINDOW: &str = "CabinetWClass";
const TAB: &str = "ShellTabWindowClass";
/// The thread and the process that made a window.
fn maker(h: HWND) -> (u32, u32) {
    let mut process = 0;
    let thread = unsafe { GetWindowThreadProcessId(h, Some(&mut process)) };
    (thread, process)
}
fn process_of(h: HWND) -> u32 {
    maker(h).1
}
fn shift_is_down() -> bool {
    unsafe { GetAsyncKeyState(VK_SHIFT.0 as i32) < 0 }
}
fn open_windows() -> Vec<HWND> {
    let mut all = vec![];
    let mut last = None;
    while let Ok(h) = unsafe { FindWindowExW(None, last, windows::core::w!("CabinetWClass"), None) }
    {
        all.push(h);
        last = Some(h)
    }
    all
}

/// The program behind a process, by its full path.
fn program(pid: u32) -> Option<PathBuf> {
    unsafe {
        let process = Process(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        let mut path = [0u16; 1024];
        let mut len = path.len() as u32;
        let to = PWSTR(path.as_mut_ptr());
        QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, to, &mut len).ok()?;
        Some(String::from_utf16_lossy(&path[..len as usize]).into())
    }
}
/// What a process was started with, as Task Manager shows it.
fn command_line(pid: u32) -> Option<String> {
    windows_core::link!("ntdll.dll" "system" fn NtQueryInformationProcess(process: HANDLE, class: u32, to: *mut core::ffi::c_void, len: u32, used: *mut u32) -> i32);
    const COMMAND_LINE: u32 = 60;
    unsafe {
        let process = Process(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?);
        // The text follows the header in the same block, as the header says.
        let mut block = vec![0u64; 8200];
        let size = size_of_val(&block[..]) as u32;
        let to = block.as_mut_ptr().cast();
        let told = NtQueryInformationProcess(process.0, COMMAND_LINE, to, size, &mut 0);
        if told != 0 {
            return None;
        }
        let text = &*block.as_ptr().cast::<UNICODE_STRING>();
        let text = std::slice::from_raw_parts(text.Buffer.0, text.Length as usize / 2);
        Some(String::from_utf16_lossy(text))
    }
}
impl FileManager {
    /// Whether a window is this file manager's.
    pub fn owns_window(&self, raw: isize) -> bool {
        program(process_of(handle(raw))).is_some_and(|p| self.owns(&p))
    }
}
/// The file manager's windows that can be seen now.
pub fn windows_of(manager: &FileManager) -> HashSet<isize> {
    struct Look<'a> {
        manager: &'a FileManager,
        known: HashMap<u32, bool>,
        found: HashSet<isize>,
    }
    unsafe extern "system" fn each(h: HWND, to: LPARAM) -> windows::core::BOOL {
        let look = &mut *(to.0 as *mut Look);
        let tool = GetWindowLongPtrW(h, GWL_EXSTYLE) & WS_EX_TOOLWINDOW.0 as isize != 0;
        if IsWindowVisible(h).as_bool() && !tool && GetWindowTextLengthW(h) > 0 {
            let pid = process_of(h);
            let manager = look.manager;
            let owns = || program(pid).is_some_and(|p| manager.owns(&p));
            if *look.known.entry(pid).or_insert_with(owns) {
                look.found.insert(h.0 as isize);
            }
        }
        true.into()
    }
    let mut look = Look {
        manager,
        known: HashMap::new(),
        found: HashSet::new(),
    };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&raw mut look as isize));
    }
    look.found
}
/// Whether the file manager has shown a window it did not have before, or
/// has come to the front with one it had.
fn has_come(manager: &FileManager, before: &HashSet<isize>, front: isize) -> bool {
    let now = windows_of(manager);
    let leads = unsafe { GetForegroundWindow() }.0 as isize;
    now.iter().any(|w| !before.contains(w)) || leads != front && now.contains(&leads)
}
/// Wait for that, for as long as it may take to start.
pub fn arrives(manager: &FileManager, before: &HashSet<isize>) -> bool {
    let end = Instant::now() + Duration::from_secs(4);
    let front = unsafe { GetForegroundWindow() }.0 as isize;
    while Instant::now() < end {
        if has_come(manager, before, front) {
            return true;
        }
        std::thread::sleep(STEP)
    }
    false
}

/// An Explorer window, or a tab in one, on its way to the file manager.
struct OnItsWay {
    shared: Arc<Shared>,
    manager: FileManager,
    window: HWND,
    tab: Option<HWND>,
    veil: Option<Veil>,
    reader: Reader,
    /// Explorer has shown the window, seen or not.
    shown: bool,
    /// The file manager's windows, and the one in front, before it started.
    before: HashSet<isize>,
    front: isize,
}
impl Desk for OnItsWay {
    fn now(&self) -> Instant {
        Instant::now()
    }
    fn rest(&mut self) -> bool {
        std::thread::sleep(STEP);
        self.shown |= unsafe { IsWindowVisible(self.window) }.as_bool();
        !self.shared.stopped.load(SeqCst) && self.veil.as_ref().is_none_or(Veil::holds)
    }
    fn look(&mut self) -> Look {
        self.reader.look()
    }
    fn start(&mut self, place: &Place, chosen: Option<&Path>) -> bool {
        self.before = windows_of(&self.manager);
        self.front = unsafe { GetForegroundWindow() }.0 as isize;
        match (place, chosen) {
            (Place::Home, _) => self.manager.open_home(),
            (Place::Folder(_), Some(file)) => self.manager.show(file),
            (Place::Folder(folder), None) => self.manager.open(folder),
        }
    }
    fn arrived(&mut self) -> bool {
        has_come(&self.manager, &self.before, self.front)
    }
    fn close(&mut self) {
        /// Explorer's own command for Ctrl+W, sent to the tab itself. Closing
        /// the window would take the other tabs with it.
        const CLOSE_TAB: usize = 0xa021;
        unsafe {
            let _ = match self.tab {
                Some(tab) => PostMessageW(Some(tab), WM_COMMAND, WPARAM(CLOSE_TAB), LPARAM(1)),
                None => PostMessageW(Some(self.window), WM_CLOSE, WPARAM(0), LPARAM(0)),
            };
        }
    }
    fn gone(&mut self) -> bool {
        // Explorer may keep a closed window, hidden, for the next time. One
        // that was never shown may still be on its way up.
        let hidden = self.shown && !unsafe { IsWindowVisible(self.window) }.as_bool();
        hidden || !unsafe { IsWindow(Some(self.tab.unwrap_or(self.window))) }.as_bool()
    }
}
fn follow(shared: &Arc<Shared>, manager: FileManager, window: HWND, tab: Option<HWND>) -> End {
    let mut way = OnItsWay {
        shared: shared.clone(),
        manager,
        window,
        tab,
        // A window that is already open stays in sight: only its tab goes.
        veil: tab.is_none().then(|| Veil::new(window)).flatten(),
        reader: Reader::new(window, tab),
        shown: false,
        before: HashSet::new(),
        front: 0,
    };
    // The thread that listens counts from here how long it is hidden.
    shared.tell(WM_NULL);
    rules::hand_over(&mut way, &GUARD)
}
impl Shared {
    fn begin(self: &Arc<Self>, raw: isize) {
        let (thread, _) = maker(handle(raw));
        let shift = shift_is_down();
        if !self.windows().takes(raw, thread, shift, Instant::now()) {
            if shift {
                self.tell(KEPT)
            }
            return;
        }
        let me = self.clone();
        let started = apart(move || {
            let end = FileManager::current().map(|m| follow(&me, m, handle(raw), None));
            // One that Windows only made ready is looked at when it is shown.
            let seen = unsafe { IsWindowVisible(handle(raw)) }.as_bool();
            if end != Some(End::Handed) && seen {
                me.keep(raw)
            } else {
                me.windows().busy.remove(&raw);
            }
        });
        if !started {
            self.keep(raw)
        }
    }
    /// A tab was made. In a window that is open already, it may be a folder
    /// that another program asked for.
    fn tab(self: &Arc<Self>, raw: isize) {
        let made = Instant::now();
        if self.windows().kept.is_empty() || shift_is_down() {
            return;
        }
        let me = self.clone();
        apart(move || {
            let tab = handle(raw);
            // It is made apart from the window and joined to it.
            let window = (0..60).find_map(|_| {
                let root = unsafe { GetAncestor(tab, GA_ROOT) };
                if is(root, FOLDER_WINDOW) {
                    return Some(root);
                }
                std::thread::sleep(STEP);
                None
            });
            let Some(window) = window else { return };
            // Nobody makes a tab by hand in a minimized window, though
            // Windows may still call it the one in front.
            let minimized = unsafe { IsIconic(window) }.as_bool();
            // Coming to the front is part of the same request. Give it time
            // to be reported.
            std::thread::sleep(Duration::from_millis(50));
            let front = me.windows().front_for(window.0 as isize, made);
            if front.is_some_and(|f| minimized || rules::sent(f)) {
                if let Some(manager) = FileManager::current() {
                    follow(&me, manager, window, Some(tab));
                }
            }
        });
    }
    /// Any program has shown a window. Explorer's is caught here where it did
    /// not come to the front first.
    fn appeared(self: &Arc<Self>, raw: isize) {
        if is(handle(raw), FOLDER_WINDOW) {
            return self.begin(raw);
        }
        // Most windows end here, for the price of one name.
        let process = process_of(handle(raw));
        if program(process).is_some_and(|p| selects(&p)) {
            let me = self.clone();
            self.listed.fetch_add(1, SeqCst);
            let started = apart(move || {
                let owner = FileManager::current().filter(|m| m.owns_window(raw));
                let asked = owner.zip(command_line(process)).and_then(|(m, line)| {
                    let folder = m.folder_in(&line).filter(|f| f.is_dir())?;
                    let file = stand::asked_for(&folder, handle(raw), &me.stopped)?;
                    Some((m, file))
                });
                me.listed.fetch_sub(1, SeqCst);
                if let Some((manager, file)) = asked {
                    stand::show_again(&manager, handle(raw), &file)
                }
            });
            if !started {
                self.listed.fetch_sub(1, SeqCst);
            }
        }
    }
    /// Hear of new tabs in the windows that stay with Explorer. Each of them
    /// may be in a process of its own. With none open there is no hook.
    fn hear_tabs(&self, hooks: &mut HashMap<u32, Option<Hook>>) {
        let mut windows = self.windows();
        windows
            .kept
            .retain(|raw, k| maker(handle(*raw)).0 == k.thread);
        let open: HashSet<u32> = windows
            .kept
            .keys()
            .map(|raw| process_of(handle(*raw)))
            .collect();
        hooks.retain(|process, _| open.contains(process));
        for process in open {
            hooks
                .entry(process)
                .or_insert_with(|| Hook::new(EVENT_OBJECT_CREATE, process));
        }
    }
}

thread_local! {
    /// What the thread that listens hands its events to.
    static LISTENS: RefCell<Option<Arc<Shared>>> = const { RefCell::new(None) };
}
unsafe extern "system" fn heard(
    _: HWINEVENTHOOK,
    event: u32,
    h: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if object != OBJID_WINDOW.0 || child != 0 {
        return;
    }
    let Some(shared) = LISTENS.with_borrow(Option::clone) else {
        return;
    };
    let raw = h.0 as isize;
    if event == EVENT_SYSTEM_FOREGROUND {
        shared.windows().front = Some((raw, Instant::now()));
    }
    // Explorer brings a new window to the front before it shows it, so this
    // is the first that is heard of one.
    if is(h, FOLDER_WINDOW) {
        shared.begin(raw)
    } else if event == EVENT_OBJECT_CREATE && is(h, TAB) {
        shared.tab(raw)
    }
}
struct Hook(HWINEVENTHOOK);
impl Hook {
    fn new(event: u32, process: u32) -> Option<Self> {
        let flags = WINEVENT_OUTOFCONTEXT;
        let h = unsafe { SetWinEventHook(event, event, None, Some(heard), process, 0, flags) };
        (!h.is_invalid()).then_some(Self(h))
    }
}
impl Drop for Hook {
    fn drop(&mut self) {
        unsafe {
            let _ = UnhookWinEvent(self.0);
        }
    }
}

/// The watch, from when it is made until it is dropped. Nothing of it is
/// left while the setting is off.
pub struct Watch {
    thread: u32,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Watch {
    /// `kept` is called when a window that was on its way, or could have been,
    /// stays with Explorer after all.
    pub fn new(kept: impl Fn() + Send + 'static) -> Option<Self> {
        let (tell, told) = mpsc::channel();
        let worker = std::thread::Builder::new()
            .name("folder watch".into())
            .spawn(move || listen(&tell, &kept))
            .ok()?;
        Some(Self {
            thread: told.recv().ok()?,
            worker: Some(worker),
        })
    }
    /// A window of any program has appeared.
    pub fn appeared(&self, window: isize) {
        unsafe {
            let _ = PostThreadMessageW(self.thread, APPEARED, WPARAM(window as _), LPARAM(0));
        }
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            let _ = PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
fn listen(tell: &mpsc::Sender<u32>, kept: &dyn Fn()) {
    let mut msg = MSG::default();
    let thread = unsafe {
        // A thread has a queue once it has looked for one.
        let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
        GetCurrentThreadId()
    };
    let shared = Arc::new(Shared {
        thread,
        ..Default::default()
    });
    LISTENS.set(Some(shared.clone()));
    for h in open_windows() {
        veil::recover(h);
        if unsafe { IsWindowVisible(h) }.as_bool() {
            let (thread, _) = maker(h);
            shared.windows().keep(h.0 as isize, thread, Instant::now())
        }
    }
    // Any window coming to the front is reported, which is about once for
    // each time someone switches. `explorer.exe <folder>` makes its window in
    // a new process every time, so there is no single one to listen to.
    let _front = Hook::new(EVENT_SYSTEM_FOREGROUND, 0);
    let mut tabs = HashMap::new();
    shared.hear_tabs(&mut tabs);
    unsafe {
        let _ = tell.send(thread);
        'listen: loop {
            wait(veil::let_go_late().unwrap_or(INFINITE));
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                match msg.message {
                    WM_QUIT => break 'listen,
                    APPEARED if msg.hwnd.is_invalid() => shared.appeared(msg.wParam.0 as _),
                    KEPT if msg.hwnd.is_invalid() => {
                        shared.hear_tabs(&mut tabs);
                        kept()
                    }
                    _ => {
                        DispatchMessageW(&msg);
                    }
                }
            }
        }
    }
    // Whatever is under way stops, and its window is back at once.
    shared.stopped.store(true, SeqCst);
    let_go_all();
    LISTENS.set(None);
    // Sable may be closing. An entry left in Windows' list would hold up
    // every later "Show in folder" for that folder, so they go first.
    let end = Instant::now() + Duration::from_millis(400);
    while shared.listed.load(SeqCst) > 0 && Instant::now() < end {
        std::thread::sleep(STEP)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_window_is_taken_once_and_never_with_shift() {
        let now = Instant::now();
        let mut w = Windows::default();
        assert!(w.takes(1, 7, false, now));
        // It is reported when it comes to the front and again when shown.
        assert!(!w.takes(1, 7, false, now));
        w.keep(1, 7, now);
        assert!(!w.takes(1, 7, false, now));
        // Shift keeps it, also after the key is up.
        assert!(!w.takes(2, 8, true, now));
        assert!(!w.takes(2, 8, false, now));
        // A new window with an old number is a new window.
        assert!(w.takes(2, 9, false, now));
    }
    #[test]
    fn a_tab_is_judged_by_how_long_its_window_was_in_front() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let mut w = Windows::default();
        assert_eq!(w.front_for(1, at(10)), None);
        w.keep(1, 7, at(100));
        // The first tab of a window that was then kept is not a new one.
        assert_eq!(w.front_for(1, at(90)), None);
        assert_eq!(w.front_for(1, at(200)), Some(None));
        w.front = Some((1, at(500)));
        assert_eq!(
            w.front_for(1, at(700)),
            Some(Some(Duration::from_millis(200)))
        );
        // It came forward just after the tab was made, for that tab.
        assert_eq!(w.front_for(1, at(450)), Some(Some(Duration::ZERO)));
        w.front = Some((2, at(800)));
        assert_eq!(w.front_for(1, at(900)), Some(None));
    }
    /// A window that Explorer never lists: it is hidden while it is read, and
    /// back in sight at once when the watch ends. The window is this test's
    /// own, one point wide and off every display.
    #[test]
    fn a_window_on_its_way_is_back_when_the_watch_ends() {
        let _alone = veil::alone();
        let style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let made = unsafe {
            let class = windows::core::w!("STATIC");
            let shown = WS_POPUP | WS_VISIBLE;
            CreateWindowExW(
                style, class, None, shown, -32000, -32000, 1, 1, None, None, None, None,
            )
        };
        let window = Window(made.unwrap());
        let raw = window.0 .0 as isize;
        let shared = Arc::new(Shared::default());
        let me = shared.clone();
        let (tell, told) = mpsc::channel();
        let started = apart(move || {
            let manager = FileManager {
                name: "x".into(),
                exe: r"C:\nowhere\x.exe".into(),
                folder: r#""%1""#.into(),
                home: String::new(),
            };
            tell.send(follow(&me, manager, handle(raw), None)).unwrap()
        });
        assert!(started);
        let mut msg = MSG::default();
        // Changing its style asks this thread, so it has to listen.
        let mut listen = |until: &dyn Fn() -> bool| {
            let end = Instant::now() + Duration::from_secs(3);
            while !until() && Instant::now() < end {
                unsafe {
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        DispatchMessageW(&msg);
                    }
                }
                std::thread::sleep(Duration::from_millis(1))
            }
        };
        let clear = || {
            let mut alpha = 255;
            let known =
                unsafe { GetLayeredWindowAttributes(window.0, None, Some(&mut alpha), None) };
            known.is_ok() && alpha == 0
        };
        listen(&clear);
        assert!(clear() && held(raw));
        // Giving it back does not wait for the window, which is not
        // answering now.
        let start = Instant::now();
        let_go_all();
        assert!(!held(raw) && !clear());
        assert!(start.elapsed() < Duration::from_millis(100));
        // Whoever was following it stops, and leaves it as it was.
        let end = std::cell::Cell::new(None);
        listen(&|| {
            end.set(end.get().or(told.try_recv().ok()));
            end.get().is_some()
        });
        assert_eq!(end.get(), Some(End::Stopped));
        let now = unsafe { GetWindowLongPtrW(window.0, GWL_EXSTYLE) };
        assert_eq!(now, style.0 as isize);
        assert!(unsafe { IsWindowVisible(window.0) }.as_bool());
    }
    /// The watch starts and ends without waiting for anything, and leaves no
    /// thread behind.
    #[test]
    fn the_watch_leaves_nothing_behind() {
        let _alone = veil::alone();
        for _ in 0..3 {
            let watch = Watch::new(|| {}).unwrap();
            watch.appeared(0);
            let start = Instant::now();
            drop(watch);
            assert!(start.elapsed() < Duration::from_millis(500));
        }
    }
    /// The watch sleeps until a window comes to the front, so its thread uses
    /// no processor cycle at all while nobody switches windows.
    #[test]
    #[ignore = "Takes ten seconds, in which no window may come to the front"]
    fn the_watch_costs_nothing_at_rest() {
        let _alone = veil::alone();
        windows_core::link!("kernel32.dll" "system" fn QueryThreadCycleTime(thread: HANDLE, cycles: *mut u64) -> windows::core::BOOL);
        let watch = Watch::new(|| {}).unwrap();
        let used = || unsafe {
            let access = THREAD_QUERY_LIMITED_INFORMATION;
            let thread = Process(OpenThread(access, false, watch.thread).unwrap());
            let mut cycles = 0;
            assert!(QueryThreadCycleTime(thread.0, &mut cycles).as_bool());
            cycles
        };
        std::thread::sleep(Duration::from_millis(500));
        let before = used();
        std::thread::sleep(Duration::from_secs(10));
        assert_eq!(used() - before, 0);
    }
    #[test]
    fn this_process_is_found_with_its_command_line() {
        let pid = unsafe { GetCurrentProcessId() };
        assert_eq!(program(pid), std::env::current_exe().ok());
        let line = command_line(pid).unwrap();
        assert!(line.contains("platform_win"), "{line}");
    }
}
